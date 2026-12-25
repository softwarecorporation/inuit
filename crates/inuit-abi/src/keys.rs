//! One event, with the field and one-shot capture owned by the guest.
use super::{EditReport, EditRequest, INVALID, NO_ROOM, OK, bytes, edit, inuit_edit};
use core::fmt::{self, Write};
use inuit_inaug::{KeyInput, KeyPhase, KeyRoute};

/// The name of the key with a usage code of a keyboard, or `None` when the
/// code names no key. It is for the tests that compare the names with the code
/// of Inauguration that gives them.
pub fn key_name(code: u32) -> Option<&'static str> {
    place(code)
}

/// The name of a key that modifies others, or `None` when the code is not one
/// of them. It is for the tests that compare the names with the code of
/// Inauguration that gives them.
pub fn modifier_name(code: u32) -> Option<&'static str> {
    modifier(code)
}

#[repr(C)]
#[derive(Default)]
pub struct KeyRequest {
    pub size: u32,
    pub version: u32,
    pub phase: u32,
    pub usage_page: u32,
    pub usage: u32,
    pub kind: u32,
    pub logical: u32,
    pub modifiers: u32,
    pub commit_offset: u32,
    pub commit_len: u32,
    pub buffer: *const u8,
    pub buffer_len: u32,
    pub focused: u32,
    pub capture: u32,
    pub text_len: u32,
    pub caret: u32,
    pub anchor: u32,
    pub text: *const u8,
    pub out: *mut u8,
    pub out_len: u32,
}

/// The v1 prefix followed by the screen that supplies visual rows for Up/Down.
#[repr(C)]
pub struct MultilineKeyRequest {
    pub key: KeyRequest,
    pub screen: *const super::RenderRequest,
}

#[repr(C)]
pub struct KeyReport {
    pub size: u32,
    pub version: u32,
    pub code: u32,
    pub handled: u32,
    pub effect: u32,
    pub suppress_text: u32,
    pub capture: u32,
    pub op: u32,
    pub needed: u32,
    pub caret: u32,
    pub anchor: u32,
    pub line_len: u32,
    pub line: [u8; 128],
}

const DOWN: u32 = 1;
const UP: u32 = 2;
const REPEAT: u32 = 3;
const REPORT: u32 = 1;
const EDIT: u32 = 2;
const CAPTURED: u32 = 3;
const CANCELLED: u32 = 4;
const CTRL: u32 = 0x11;
const SHIFT: u32 = 0x22;
const ALT: u32 = 0x44;
const META: u32 = 0x88;

/// Report a key and optionally edit the focused field. See `inuit_keys.h`.
///
/// # Safety
/// The request must be readable through its size word and for the declared
/// size. All buffers must be valid for their lengths. The report and output
/// must be writable, exclusive and disjoint from each other and the inputs.
/// A v2 request must also lend the render request and its exclusive scratch.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn inuit_key(request: *const KeyRequest, report: *mut KeyReport) -> u32 {
    if report.is_null() || !report.is_aligned() {
        return INVALID;
    }
    // SAFETY: the report consists entirely of integers, and is exclusively ours.
    let out = unsafe {
        report.write_bytes(0, 1);
        &mut *report
    };
    out.size = size_of::<KeyReport>() as u32;
    out.version = 1;
    out.code = INVALID;
    if request.is_null() || !request.is_aligned() {
        return INVALID;
    }
    // SAFETY: read only the size before borrowing a complete v1 request.
    let size = unsafe { request.cast::<u32>().read() } as usize;
    if size != size_of::<KeyRequest>() && size != size_of::<MultilineKeyRequest>() {
        return INVALID;
    }
    let event = unsafe { &*request };
    let screen = match event.version {
        1 if size == size_of::<KeyRequest>() => None,
        2 if size == size_of::<MultilineKeyRequest>() => {
            // SAFETY: size covers the trailing pointer and the caller lends its target.
            let ptr = unsafe { (*request.cast::<MultilineKeyRequest>()).screen };
            if ptr.is_null() || !ptr.is_aligned() { return INVALID; }
            Some(unsafe { &*ptr })
        }
        _ => return INVALID,
    };
    out.code = match dispatch(event, screen, out) {
        Ok(()) => OK,
        Err(code) => code,
    };
    out.code
}

fn dispatch(e: &KeyRequest, screen: Option<&super::RenderRequest>, out: &mut KeyReport) -> Result<(), u32> {
    if !(DOWN..=REPEAT).contains(&e.phase)
        || e.modifiers > 0x7ff
        || e.usage_page > 0xffff
        || e.usage > 0xffff
    {
        return Err(INVALID);
    }
    let end = e.commit_offset.checked_add(e.commit_len).ok_or(INVALID)?;
    let buffer = bytes(e.buffer, e.buffer_len)?;
    let commit = buffer
        .get(e.commit_offset as usize..end as usize)
        .ok_or(INVALID)?;
    let commit = core::str::from_utf8(commit).map_err(|_| INVALID)?;
    if commit.chars().any(char::is_control) {
        return Err(INVALID);
    }
    let physical = if e.usage_page == 7 { e.usage } else { 0 };
    let mut utf8 = [0; 4];
    let named = if e.kind == 1 { e.logical } else { 0 };
    let name: &str = match e.kind {
        1 => place(named).or_else(|| modifier(named)).ok_or(INVALID)?,
        2 if e.logical == 32 => "space",
        2 => char::from_u32(e.logical)
            .filter(|c| !c.is_control())
            .ok_or(INVALID)?
            .encode_utf8(&mut utf8),
        _ => return Err(INVALID),
    };

    let mods = e.modifiers;
    let key = modifier(physical).or_else(|| modifier(named));
    if e.capture == e.focused { out.capture = e.capture; }
    if out.capture != 0 || e.phase == UP || key.is_some() {
        let escape = named == 41 || physical == 41;
        let action = inuit_inaug::key_phase(e.phase, key.is_some(), escape).unwrap_or_else(|| {
            match (key.is_some(), e.phase) {
                (true, REPEAT) | (false, UP) => KeyPhase::Ignore,
                (true, _) => KeyPhase::Modifier,
                (false, REPEAT) => KeyPhase::Suppress,
                _ if escape => KeyPhase::Cancel,
                _ => KeyPhase::Capture,
            }
        });
        match action {
            KeyPhase::Ignore => return Ok(()),
            KeyPhase::Modifier => {
                let key = key.ok_or(INVALID)?;
                write!(out, "{{\"modifier\":\"{key}\",\"pressed\":{},\"type\":\"modifier\"}}", e.phase == DOWN)
                    .map_err(|_| NO_ROOM)?;
                out.effect = REPORT;
                return Ok(());
            }
            KeyPhase::Suppress => {
                out.suppress_text = 1;
                return Ok(());
            }
            KeyPhase::Capture | KeyPhase::Cancel => {
                out.capture = 0;
                out.suppress_text = 1;
                out.handled = 1;
                out.effect = if matches!(action, KeyPhase::Cancel) { CANCELLED } else { CAPTURED };
                return out.key(name, physical, mods);
            }
        }
    }

    let route = inuit_inaug::key_route(named, mods, screen.is_some(), e.focused != 0)
        .unwrap_or_else(|| {
            let modified = mods & (CTRL | ALT | META) != 0;
            let multiline = screen.is_some() && e.focused != 0 && !modified;
            match named {
                81 | 82 if multiline => KeyRoute::Vertical,
                40 | 88 if multiline => KeyRoute::Newline,
                _ if modified || named == 43 => KeyRoute::Report(mods),
                40 | 41 | 79..=82 | 88 => KeyRoute::Report(0),
                _ => KeyRoute::Edit,
            }
        });
    let newline = match route {
        KeyRoute::Vertical => return vertical(e, screen.ok_or(INVALID)?, out),
        KeyRoute::Newline => true,
        KeyRoute::Report(chord) => {
            out.key(name, physical, chord)?;
            out.effect = REPORT;
            false
        }
        KeyRoute::Edit => false,
    };
    let letter_a = name.eq_ignore_ascii_case("a");
    let committed = !commit.is_empty();
    let KeyInput { op, rtl_op, snap_selection, suppress_text } =
        inuit_inaug::key_input(named, mods, letter_a, committed, newline)
            .unwrap_or_else(|| rust_input(named, mods, letter_a, committed, newline));
    out.suppress_text = u32::from(suppress_text);
    if op == 0 || e.focused == 0 {
        return Ok(());
    }
    let commit = if newline { "\n" } else { commit };
    let field = core::str::from_utf8(bytes(e.text, e.text_len)?).map_err(|_| INVALID)?;
    if !field.is_char_boundary(e.caret as usize)
        || !field.is_char_boundary(e.anchor as usize)
        || (op == edit::INSERT && e.text_len.checked_add(commit.len() as u32).is_none())
    {
        return Err(INVALID);
    }
    let mut request = EditRequest {
        text: e.text,
        text_len: e.text_len,
        caret: e.caret,
        anchor: e.anchor,
        op,
        inserted: commit.as_ptr(),
        inserted_len: commit.len() as u32,
        extend: u32::from(mods & SHIFT != 0),
        out: e.out,
        out_len: e.out_len,
    };
    if rtl_op != 0 && inuit_text::starts_right(field) {
        request.op = u32::from(rtl_op);
    }
    // If both ends snap to the same grapheme, delete from a single caret.
    if snap_selection && e.caret != e.anchor {
        request.caret = super::grapheme_boundary(field, e.caret as usize) as u32;
        request.anchor = super::grapheme_boundary(field, e.anchor as usize) as u32;
    }
    let mut edit = EditReport {
        code: OK,
        needed: 0,
        caret: 0,
        anchor: 0,
    };
    // SAFETY: inuit_key lends disjoint input and output spans for this call.
    // The request and its separate report live until the editor returns.
    let code = unsafe { inuit_edit(&request, &mut edit) };
    out.needed = edit.needed;
    if code != OK { return Err(code); }
    out.caret = edit.caret;
    out.anchor = edit.anchor;
    out.op = request.op;
    out.effect = EDIT;
    out.handled = 1;
    out.suppress_text = 1;
    Ok(())
}

fn rust_input(named: u32, mods: u32, letter_a: bool, committed: bool, newline: bool) -> KeyInput {
    // Right Alt can carry a synthetic Control bit on layouts that use AltGr.
    let shortcut = mods & META != 0 || (mods & CTRL != 0 && mods & 0x40 == 0);
    let printable = matches!(named, 0 | 4..=39 | 44..=56);
    let op = if mods & META != 0 && matches!(named, 79..=82) {
        if matches!(named, 80 | 82) {
            edit::MOVE_TO_START
        } else {
            edit::MOVE_TO_END
        }
    } else if mods & 0xff == mods & META && mods & META != 0 && letter_a {
        edit::SELECT_ALL
    } else if shortcut {
        0
    } else if (printable && committed) || newline {
        edit::INSERT
    } else if mods & (CTRL | ALT | META) != 0 {
        0
    } else {
        match named {
            42 => edit::DELETE_BACKWARD,
            74 => edit::MOVE_TO_START,
            76 => edit::DELETE_FORWARD,
            77 => edit::MOVE_TO_END,
            80 => edit::MOVE_BACKWARD,
            79 => edit::MOVE_FORWARD,
            _ => 0,
        }
    };
    let rtl_op = match op {
        edit::MOVE_BACKWARD => edit::MOVE_FORWARD as u8,
        edit::MOVE_FORWARD => edit::MOVE_BACKWARD as u8,
        _ => 0,
    };
    KeyInput {
        op,
        rtl_op,
        snap_selection: matches!(op, edit::DELETE_BACKWARD | edit::DELETE_FORWARD),
        suppress_text: shortcut || !printable,
    }
}

fn vertical(e: &KeyRequest, screen: &super::RenderRequest, out: &mut KeyReport) -> Result<(), u32> {
    let field = core::str::from_utf8(bytes(e.text, e.text_len)?).map_err(|_| INVALID)?;
    if !field.is_char_boundary(e.caret as usize) || !field.is_char_boundary(e.anchor as usize) { return Err(INVALID); }
    if e.out_len < e.text_len || e.out.is_null() {
        out.needed = e.text_len;
        return Err(NO_ROOM);
    }
    let mut report = super::RenderReport::default();
    let caret = super::with_field_layout(screen, &mut report, Some(e.focused), |_, tree, layout, _, _, secure| {
        let node = tree.node(e.focused).ok_or(INVALID)?;
        let shown = if node.muted { "" } else { node.text };
        if !node.multiline || node.disabled || field != secure.unwrap_or(shown) { return Err(INVALID); }
        let laid = layout.nodes.get(e.focused as usize).ok_or(INVALID)?;
        let text = laid.text.ok_or(INVALID)?;
        let line = text.height / text.lines.max(1) as f32;
        let cells = if field.is_empty() { &[] } else { laid.cells() };
        let at = super::grapheme_boundary(field, e.caret as usize);
        let byte = secure.map_or(at, |source| inuit_core::lower::hidden_byte(source, at));
        let (x, top) = inuit_layout::field_position(shown, cells, line, byte);
        let row = if e.logical == 82 { top - line } else { top + line };
        let hit = inuit_layout::field_hit(shown, cells, line, x, row);
        Ok(secure.map_or(hit, |source| inuit_core::lower::source_byte(source, hit)))
    });
    out.needed = report.needed;
    out.caret = caret? as u32;
    out.anchor = if e.modifiers & SHIFT != 0 { super::grapheme_boundary(field, e.anchor as usize) as u32 } else { out.caret };
    // SAFETY: capacity checked above and the caller lends disjoint buffers.
    unsafe { core::ptr::copy_nonoverlapping(field.as_ptr(), e.out, field.len()) };
    out.needed = e.text_len;
    out.op = if e.logical == 82 { 9 } else { 10 };
    out.effect = EDIT;
    out.handled = 1;
    out.suppress_text = 1;
    Ok(())
}

fn modifier(code: u32) -> Option<&'static str> {
    Some(match code {
        224 | 228 => "ctrl",
        225 | 229 => "shift",
        226 | 230 => "alt",
        227 | 231 => "cmd",
        57 => "caps-lock",
        71 => "scroll-lock",
        83 => "num-lock",
        _ => return None,
    })
}

fn place(code: u32) -> Option<&'static str> {
    const KEYS: &[&str] = &[
        "a",
        "b",
        "c",
        "d",
        "e",
        "f",
        "g",
        "h",
        "i",
        "j",
        "k",
        "l",
        "m",
        "n",
        "o",
        "p",
        "q",
        "r",
        "s",
        "t",
        "u",
        "v",
        "w",
        "x",
        "y",
        "z",
        "1",
        "2",
        "3",
        "4",
        "5",
        "6",
        "7",
        "8",
        "9",
        "0",
        "enter",
        "escape",
        "backspace",
        "tab",
        "space",
        "-",
        "=",
        "[",
        "]",
        "\\",
        "#",
        ";",
        "'",
        "`",
        ",",
        ".",
        "/",
    ];
    match code {
        4..=56 => KEYS.get((code - 4) as usize).copied(),
        58..=69 => [
            "f1", "f2", "f3", "f4", "f5", "f6", "f7", "f8", "f9", "f10", "f11", "f12",
        ]
        .get((code - 58) as usize)
        .copied(),
        74..=82 => [
            "home",
            "page-up",
            "delete",
            "end",
            "page-down",
            "right",
            "left",
            "down",
            "up",
        ]
        .get((code - 74) as usize)
        .copied(),
        88 => Some("enter"),
        _ => None,
    }
}

impl Write for KeyReport {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let at = self.line_len as usize;
        self.line
            .get_mut(at..at + text.len())
            .ok_or(fmt::Error)?
            .copy_from_slice(text.as_bytes());
        self.line_len += text.len() as u32;
        Ok(())
    }
}

impl KeyReport {
    fn key(&mut self, name: &str, physical: u32, mods: u32) -> Result<(), u32> {
        self.write_str("{\"key\":\"").map_err(|_| NO_ROOM)?;
        self.chord(name, mods).map_err(|_| NO_ROOM)?;
        if let Some(place) = place(physical) {
            self.write_str("\",\"physical\":\"").map_err(|_| NO_ROOM)?;
            self.chord(place, mods).map_err(|_| NO_ROOM)?;
        }
        self.write_str("\",\"type\":\"key\"}").map_err(|_| NO_ROOM)
    }

    fn chord(&mut self, name: &str, mods: u32) -> fmt::Result {
        for (mask, prefix) in [
            (CTRL, "ctrl+"),
            (ALT, "alt+"),
            (SHIFT, "shift+"),
            (META, "cmd+"),
        ] {
            if mods & mask != 0 {
                self.write_str(prefix)?;
            }
        }
        // Arrow reports usually write the same lowercase name twice.
        if name.bytes().all(|b| b.is_ascii_lowercase()) {
            return self.write_str(name);
        }
        for c in name.chars().flat_map(char::to_lowercase) {
            if matches!(c, '"' | '\\') {
                self.write_char('\\')?;
            }
            self.write_char(c)?;
        }
        Ok(())
    }
}
