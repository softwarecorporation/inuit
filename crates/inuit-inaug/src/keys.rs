//! The binding of `inaug/input/keys.in`, key names and edit operations. A name is written
//! into memory the caller lends, because a library cannot hold read-only data
//! for the Mac.

/// Writes the name of a key to `out`, which has `room` bytes.
///
/// Returns the length of the name, or 0 when the code names no key. The name
/// is written only when `room` is at least its length, which is never more than
/// ten bytes.
///
/// # Safety
///
/// Lend `room` writable bytes at `out`.
pub type Naming = unsafe extern "C" fn(code: usize, out: *mut u8, room: usize) -> usize;

pub enum KeyPhase {
    Ignore,
    Modifier,
    Suppress,
    Capture,
    Cancel,
}

/// For modifiers, releases and keys with a live capture only.
#[inline]
pub fn key_phase(phase: u32, modifier: bool, escape: bool) -> Option<KeyPhase> {
    #[cfg(inauguration_keys)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-key-phase"]
            safe fn decide(phase: usize, modifier: usize, escape: usize) -> usize;
        }
        return Some(match decide(phase as usize, modifier as usize, escape as usize) {
            0 => KeyPhase::Ignore,
            1 => KeyPhase::Modifier,
            2 => KeyPhase::Suppress,
            3 => KeyPhase::Capture,
            4 => KeyPhase::Cancel,
            _ => return None,
        });
    }
    #[cfg(not(inauguration_keys))]
    let _ = (phase, modifier, escape);
    None
}

/// What to do after capture, before selecting the logical edit.
pub enum KeyRoute {
    Edit,
    Vertical,
    Newline,
    Report(u32),
}

pub fn key_route(code: u32, modifiers: u32, screen: bool, focused: bool) -> Option<KeyRoute> {
    #[cfg(inauguration_keys)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-key-route"]
            safe fn route(code: usize, modifiers: usize, screen: usize, focused: usize) -> usize;
        }
        return Some(match route(code as usize, modifiers as usize, screen as usize, focused as usize) {
            0 => KeyRoute::Edit,
            1 => KeyRoute::Vertical,
            2 => KeyRoute::Newline,
            chord => KeyRoute::Report((chord - 3) as u32),
        });
    }
    #[cfg(not(inauguration_keys))]
    let _ = (code, modifiers, screen, focused);
    None
}

/// The logical edit and whether the host should suppress subsequent text.
pub struct KeyInput {
    pub op: u32,
    /// Zero when the edit is independent of the field direction.
    pub rtl_op: u8,
    pub snap_selection: bool,
    pub suppress_text: bool,
}

#[inline]
pub fn key_input(
    code: u32, modifiers: u32, letter_a: bool, committed: bool, newline: bool,
) -> Option<KeyInput> {
    #[cfg(inauguration_keys)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-key-input"]
            safe fn input(code: usize, mods: usize, a: usize, committed: usize, newline: usize) -> usize;
        }
        let result = input(
            code as usize, modifiers as usize, letter_a as usize, committed as usize, newline as usize,
        );
        return Some(KeyInput {
            op: (result & 0xff) as u32,
            rtl_op: (result >> 16) as u8,
            snap_selection: result & 0x200 != 0,
            suppress_text: result & 0x100 != 0,
        });
    }
    #[cfg(not(inauguration_keys))]
    let _ = (code, modifiers, letter_a, committed, newline);
    None
}

/// The logical edit before a right-to-left field reverses horizontal arrows.
pub fn key_edit(code: u32, modifiers: u32, letter_a: bool, insert: bool) -> Option<u32> {
    #[cfg(inauguration_keys)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-key-edit"]
            safe fn edit(code: usize, modifiers: usize, letter_a: usize, insert: usize) -> usize;
        }
        return Some(edit(code as usize, modifiers as usize, letter_a as usize, insert as usize) as u32);
    }
    #[cfg(not(inauguration_keys))]
    let _ = (code, modifiers, letter_a, insert);
    None
}

/// The functions of `inaug/input/keys.in`, each with the C calling convention.
pub struct Keys {
    /// The name of the key with a usage code of a keyboard, as `place` gives
    /// it in the Rust.
    pub place: Naming,
    /// The name of a key that modifies others, as `modifier` gives it.
    pub modifier: Naming,
}

/// The functions of `inaug/input/keys.in`, or `None` without the library.
#[cfg(inauguration_keys)]
pub fn keys() -> Option<&'static Keys> {
    unsafe extern "C" {
        #[link_name = "inuit-key-place"]
        fn place(code: usize, out: *mut u8, room: usize) -> usize;
        #[link_name = "inuit-key-modifier"]
        fn modifier(code: usize, out: *mut u8, room: usize) -> usize;
    }
    static KEYS: Keys = Keys { place, modifier };
    crate::given(&KEYS)
}

#[cfg(not(inauguration_keys))]
pub fn keys() -> Option<&'static Keys> {
    None
}
