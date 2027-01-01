//! The state of the fields of a screen, for a program that draws it on a host.
//!
//! Whoever draws a screen keeps the state of its fields: their text, where the
//! caret is and where the selection starts. [`Fields`] is that keeper for the
//! window and for the script of the headless command. It keeps the state of the
//! one input that has the focus, changes it with the pure functions of
//! `inuit_core::edit`, and writes it into the context that binds the screen
//! before the screen is read again: the text at the binding of the input, and
//! the caret under `inuit.fields`, as the reader of the core expects.
//!
//! A guest with no allocator keeps its own state and edits through
//! `inuit_edit`, the C function over the same functions.

use inuit_core::edit::{self, Field, Move, scalar_offset};
use inuit_core::lower::{hidden_byte, source_byte};
use inuit_core::scratch::Scratch;
use inuit_core::tree::{Kind, Selection};
use inuit_window::{Chord, Input, Key};
use serde_json::{json, Value};

use crate::Frame;

fn value<'a>(frame: &Frame<'a>, node: &inuit_core::Node<'a>) -> &'a str {
    if node.muted { return ""; }
    frame.secure_fields.iter().find(|(path, _)| std::ptr::eq(*path, node.path)).map_or(node.text, |(_, text)| *text)
}

/// A change made to the text of a field.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The key of the input, by which a script names it.
    pub key: String,
    /// The path of the input in the screen.
    pub path: String,
    /// The text of the field after the change.
    pub value: String,
}

/// Remember only when a field needs no visual stop map, until its text changes.
#[derive(Debug, PartialEq)]
enum ArrowOrder {
    Check,
    Ascii,
    Logical,
}

/// The state of the input that has the focus.
#[derive(Debug)]
struct Focused {
    key: String,
    path: String,
    location: crate::links::Anchor,
    /// The binding of the input, which names where its text lives in the
    /// context.
    bind: String,
    text: String,
    arrows: ArrowOrder,
    /// The text as it was last reported in a change, which the text of a
    /// composition is not part of until it is confirmed.
    confirmed: String,
    /// A selection move needs a redraw but does not invalidate a twin's focus.
    pending_change: bool,
    /// The confirmed text when a model update first failed before sync.
    before_retry: Option<Box<str>>,
    selection: Selection,
    /// The text an input method is composing, as the first byte of it and the
    /// byte after its last in `text`.
    marked: Option<(usize, usize)>,
    paragraph: Option<Paragraph>,
}

pub(super) struct SavedEditor(Focused, Option<Ring>);

#[derive(Debug, Default)]
struct Paragraph {
    cells: Vec<inuit_text::Cell>,
    mask: Option<String>,
    line: f32,
    column: Option<f32>,
    dirty: bool,
}

impl Paragraph {
    fn hit(&self, text: &str, x: f32, top: f32) -> usize {
        let byte = inuit_layout::field_hit(self.mask.as_deref().unwrap_or(text), &self.cells, self.line, x, top);
        if self.mask.is_some() { source_byte(text, byte) } else { byte }
    }
}

// Both the text node and the anchor can share a path with a sibling.
#[derive(Clone, Debug)]
pub(crate) struct Ring {
    path: String,
    anchor: crate::links::Anchor,
    style: Value,
}

/// The fields of a screen: which input has the focus, and its state.
#[derive(Debug, Default)]
pub struct Fields {
    focused: Option<Focused>,
    keyboard: Option<Ring>,
    /// The styles of the `focus:` utilities of the screen, each resolved once.
    styles: std::collections::HashMap<String, Value>,
    /// The memory the edits of the core write into.
    scratch: Vec<u8>,
}

impl Fields {
    /// A keeper with no field focused.
    pub fn new() -> Self {
        Self::default()
    }

    /// The key of the input that has the focus, when one does.
    pub fn focused_key(&self) -> Option<&str> {
        self.focused.as_ref().map(|focused| focused.key.as_str())
    }

    /// The path of the input that has the focus. Explicit ids can repeat.
    pub fn focused_path(&self) -> Option<&str> {
        self.focused.as_ref().map(|focused| focused.path.as_str())
    }

    pub(super) fn has_controls(frame: &Frame<'_>) -> bool {
        Self::controls(frame, 0, false, &mut |_| true)
    }

    // Siblings are contiguous in storage, but Tab visits their subtrees in order.
    fn controls<'a>(frame: &Frame<'a>, index: u32, backward: bool, visit: &mut impl FnMut((u32, &'a str, Option<usize>)) -> bool) -> bool {
        let node = &frame.screen.nodes[index as usize];
        if node.disabled { return false; }
        let control = matches!(node.kind, Kind::Button | Kind::Input);
        let mut links = node.inline.chunk_by(|a, b| a.link == b.link)
            .filter_map(|group| group[0].link.map(|link| (index, link.path, Some(group.last().unwrap().end))));
        if backward {
            node.children().rev().any(|child| Self::controls(frame, child, true, visit))
                || links.rev().any(&mut *visit)
                || (control && visit((index, node.path, None)))
        } else {
            (control && visit((index, node.path, None)))
                || links.any(&mut *visit)
                || node.children().any(|child| Self::controls(frame, child, false, visit))
        }
    }

    pub(crate) fn advance(&mut self, frame: &Frame<'_>, backward: bool, current_node: Option<usize>, leave: impl FnOnce(&mut Self)) -> Result<Option<(u32, Value)>, String> {
        let path = self.keyboard_focus().or_else(|| self.focused_path());
        let current_end = self.anchor().and_then(|a| a.end);
        let mut take_next = path.is_none();
        let mut next = None;
        let mut objects = inuit_scene::mesh::object_bounds(&frame.screen, &frame.layout);
        Self::controls(frame, 0, backward, &mut |control @ (index, target, end)| {
            let current = Some(target) == path && current_end == end && current_node.is_none_or(|i| i == index as usize);
            if objects(index as usize).is_some_and(|rect| rect.is_empty()) {
                take_next |= current;
                return false;
            }
            if take_next {
                next = Some(control);
                return true;
            }
            // Keep the first stop for wraparound or a path that disappeared.
            next.get_or_insert(control);
            take_next = current;
            false
        });
        let Some((i, target, link_end)) = next else { return Ok(None) };
        let node = &frame.screen.nodes[i as usize];
        let anchor = frame.anchor(i as usize, link_end);
        if link_end.is_some() {
            self.focus_node(frame, None, leave);
            self.keyboard = Some(Ring { path: target.to_owned(), anchor, style: Value::Null });
            return Ok(Some((i, json!({"focus":target, "type":"focus"}))));
        }
        let style = self.focus_style(node)?;
        self.focus_node(frame, Some(anchor), leave);
        self.reflow(frame);
        self.keyboard = Some(Ring { path: node.path.to_owned(), anchor, style });
        let focus = if node.key.starts_with('#') { node.path.to_owned() } else { format!("#{}", node.key) };
        Ok(Some((i, json!({"focus": focus, "type": "focus"}))))
    }

    fn focus_style(&mut self, node: &inuit_core::Node<'_>) -> Result<Value, String> {
        match crate::pointer::utilities(node, "focus:") {
            Some((_, classes)) => crate::pointer::style(&mut self.styles, &classes),
            None => Ok(json!({})),
        }
    }

    pub(crate) fn refresh_focus(&mut self, frame: &Frame<'_>) -> Result<bool, String> {
        let Some(ring) = &self.keyboard else { return Ok(false) };
        let Some(node) = frame.screen.nodes.get(ring.anchor.node).filter(|n| n.path == ring.path) else { return Ok(false) };
        let style = self.focus_style(node)?;
        if let Some(ring) = &mut self.keyboard && ring.style != style {
            ring.style = style;
            return Ok(true);
        }
        Ok(false)
    }

    /// The path of the control that has the focus of the keyboard, when one does.
    pub fn keyboard_focus(&self) -> Option<&str> {
        self.keyboard.as_ref().map(|ring| ring.path.as_str())
    }

    pub(crate) fn anchor(&self) -> Option<crate::links::Anchor> {
        self.keyboard.as_ref().map(|ring| ring.anchor).or_else(|| self.focused.as_ref().map(|field| field.location))
    }

    pub(crate) fn move_ring(&mut self, target: Option<(&str, crate::links::Anchor)>) -> Option<Ring> {
        if self.keyboard_focus().zip(self.anchor()) == target { return None; }
        let old = self.keyboard.take()?;
        self.keyboard = target.map(|(path, anchor)| Ring { path: path.to_owned(), anchor, style: old.style.clone() });
        Some(old)
    }

    pub(crate) fn ring(&self) -> Option<&Ring> {
        self.keyboard.as_ref()
    }

    pub(super) fn save_departure(&mut self, saved: &mut Option<Box<SavedEditor>>) {
        let Some(field) = self.focused.take() else { return };
        let ring = self.keyboard.take();
        // A batch can visit the published editor more than once. Keep its
        // latest departure, never the editor visited between two departures.
        match saved {
            Some(old) if old.0.location == field.location && old.0.path == field.path && old.0.bind == field.bind => {
                **old = SavedEditor(field, ring);
            }
            Some(_) => {}
            None => *saved = Some(Box::new(SavedEditor(field, ring))),
        }
    }

    pub(super) fn restore_editor(&mut self, editor: Option<Box<SavedEditor>>, resync: bool) {
        if let Some(editor) = editor {
            self.focused = Some(editor.0);
            self.keyboard = editor.1;
        } else if resync && let Some(field) = &mut self.focused {
            // Layout failed before sync. Keep the first confirmation across retries.
            field.before_retry.get_or_insert_with(|| field.confirmed.as_str().into());
        }
    }

    pub(crate) fn restore_ring(&mut self, ring: Option<Ring>) {
        // An editor opened during the refused frame cannot receive text.
        self.focused = None;
        self.keyboard = ring;
    }

    pub(crate) fn bind_focus(&self, context: &mut Value) {
        let Some(path) = self.keyboard_focus().or_else(|| self.focused_path()) else { return };
        let state = match context.get_mut("inuit") {
            Some(state) => state,
            None => &mut context["inuit"],
        };
        state["focusPath"] = json!(path);
        state["focusNode"] = json!(self.anchor().unwrap().order);
        if let Some(ring) = &self.keyboard {
            state["focus"] = match ring.anchor.end {
                Some(end) => json!({(&ring.path): {"linkNode": ring.anchor.order, "linkEnd": end}}),
                None => json!({(&ring.path): ring.style}),
            };
        }
    }

    /// Move focus in a script and prepare the context for its next frame.
    pub fn focus_step(&mut self, frame: &Frame<'_>, context: &mut Value, backward: bool) -> Result<Option<Value>, String> {
        self.bind(context);
        // Scripts address ordinary controls by path. Only inline links have
        // a node selector without the live screen's identity remapping.
        let link = self.anchor().filter(|a| a.end.is_some()).map(|a| a.node);
        let Some((index, line)) = self.advance(frame, backward, link, |_| {})? else { return Ok(None) };
        let mut scroll = crate::pointer::Pointer::default();
        scroll.reveal_focus(frame, frame.screen.scale, index, self.anchor().and_then(|a| a.end));
        scroll.bind(context);
        Ok(Some(line))
    }

    pub fn drawing_context(&self, context: &Value) -> Value {
        let mut context = context.clone();
        self.bind(&mut context);
        self.bind_focus(&mut context);
        context
    }

    pub(super) fn take_change(&mut self) -> bool {
        self.focused.as_mut().is_some_and(|field| std::mem::take(&mut field.pending_change))
    }

    pub(super) fn composing(&self) -> bool {
        self.focused.as_ref().is_some_and(|field| field.marked.is_some())
    }

    pub(super) fn anchored_editor(&self, frame: &Frame<'_>) -> Option<usize> {
        let field = self.focused.as_ref()?;
        let index = field.location.node;
        let node = frame.screen.nodes.get(index)?;
        (Self::editable(frame, node) && node.path == field.path && node.bind == field.bind).then_some(index)
    }

    /// A twin may disappear on the next frame, leaving a unique but wrong target.
    pub fn prepare_script_edit(&mut self, frame: &Frame<'_>, context: &mut Value) {
        if self.unique_script_editor(frame).is_none() {
            self.bind_confirmed(context);
            self.restore_ring(None);
        }
    }

    fn unique_script_editor(&self, frame: &Frame<'_>) -> Option<usize> {
        let field = self.focused.as_ref()?;
        let mut matches = frame.screen.nodes.iter().enumerate().filter(|(_, node)| {
            node.kind == Kind::Input && node.path == field.path && node.bind == field.bind
        });
        let (index, node) = matches.next()?;
        (matches.next().is_none() && Self::editable(frame, node)).then_some(index)
    }

    /// Resolve the script's editor after an edit changes the tree. Redraw if
    /// the caret moved to a different node or the field lost focus.
    pub fn sync_script_editor(&mut self, frame: &Frame<'_>, context: &mut Value, correcting: bool) -> bool {
        let changed = self.take_change();
        if self.focused.is_none() { return false; }
        let target = if !changed && !correcting { self.anchored_editor(frame) } else { None };
        if let Some(index) = target.or_else(|| self.unique_script_editor(frame))
            && let Some(redraw) = self.sync(frame, index, false, correcting, &mut None)
        {
            return redraw;
        }
        self.bind_confirmed(context);
        self.restore_ring(None);
        true
    }

    pub(super) fn binding(&self) -> Option<&str> {
        self.focused.as_ref().map(|f| f.bind.as_str())
    }

    /// A new model supersedes any pending retry and must match the latest edit.
    pub(super) fn begin_sync(&mut self) -> bool {
        let Some(field) = &mut self.focused else { return false };
        field.before_retry = None;
        true
    }

    /// Only called after resolving the same control. A moved row gets a new
    /// binding address, but an echo of its confirmed value keeps its preedit.
    /// If correcting focus itself moved the field again, there is no stable
    /// target for this edit. Return None so the caller drops focus.
    pub(super) fn sync(&mut self, frame: &Frame<'_>, index: usize, replaced: bool, correcting: bool, saved: &mut Option<Box<SavedEditor>>) -> Option<bool> {
        let node = &frame.screen.nodes[index];
        let location = frame.anchor(index, None);
        if let Some(field) = &mut self.focused {
            let prior = field.before_retry.take();
            let model = replaced.then(|| value(frame, node));
            if model.is_some_and(|text| field.confirmed != text && prior.as_deref() != Some(text)) {
                *saved = self.focused.take().map(|old| Box::new(SavedEditor(old, self.keyboard.clone())));
            } else {
                field.sync_line_mode(node.multiline);
                let moved = field.location != location || field.path != node.path || field.bind != node.bind;
                if moved {
                    if correcting { return None; }
                    field.location = location;
                    node.key.clone_into(&mut field.key);
                    node.path.clone_into(&mut field.path);
                    node.bind.clone_into(&mut field.bind);
                    self.move_ring(Some((node.path, location)));
                }
                return Some(moved || replaced);
            }
        }
        self.move_ring(Some((node.path, location)));
        Some(self.focus_node(frame, Some(location), |_| {}))
    }

    /// Gives the focus to the input a point of the screen is on, or takes it
    /// from every input when the point is on none or on one that is bound to
    /// nothing. Says whether the focus changed, so the caller knows to draw.
    pub fn focus(&mut self, frame: &Frame<'_>, x: f32, y: f32) -> bool {
        self.focus_reporting(frame, x, y, &mut None, |_| {})
    }

    pub(crate) fn focus_reporting(&mut self, frame: &Frame<'_>, x: f32, y: f32, change: &mut Option<Change>, leave: impl FnOnce(&mut Self)) -> bool {
        let Some(index) = frame.hit(x, y) else { return self.tap(frame, None, leave) };
        let changed = self.tap(frame, Some(index as usize), leave);
        let Some([x, y]) = inuit_scene::local_hit(&frame.screen, &frame.layout, index as usize, x, y) else { return changed };
        if self.multiline() {
            self.reflow(frame);
            let laid = &frame.layout.nodes[index as usize];
            if let Some(field) = &mut self.focused && let Some(p) = &mut field.paragraph {
                p.column = None;
                let byte = p.hit(&field.text, x - laid.text_origin.0, y - laid.text_origin.1 - p.line / 2.);
                let selection = Selection::at(byte);
                let moved = selection != field.selection;
                *change = field.select(selection);
                return changed || moved;
            }
        }
        let Some((_, stops)) = frame.input_stops.iter().find(|(id, _)| *id == index) else { return changed };
        let x = x - frame.layout.nodes[index as usize].text_origin.0;
        // A tap on the field's padding only focuses it.
        if x < 0. || stops.iter().all(|stop| stop.x < x) { return changed; }
        if let Some(field) = &mut self.focused
            && field.text == value(frame, &frame.screen.nodes[index as usize])
            && let Some(stop) = stops.iter().min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
        {
            let at = if frame.secure_fields.iter().any(|(path, _)| std::ptr::eq(*path, frame.screen.nodes[index as usize].path)) {
                source_byte(&field.text, stop.byte)
            } else { stop.byte };
            if field.selection == Selection::at(at) { return changed; }
            *change = field.select(Selection::at(at));
            return true;
        }
        changed
    }

    pub(crate) fn tap(&mut self, frame: &Frame<'_>, hit: Option<usize>, leave: impl FnOnce(&mut Self)) -> bool {
        let input = hit.filter(|&i| Self::editable(frame, &frame.screen.nodes[i]));
        let changed = self.focus_node(frame, input.map(|i| frame.anchor(i, None)), leave);
        self.keyboard.take().is_some() || changed
    }

    /// Gives the focus to the input a key names, as a script does. The node
    /// must be an input that is bound to something.
    pub fn focus_key(&mut self, frame: &Frame<'_>, key: &str) -> Result<bool, String> {
        let index = frame.screen.find(key).ok_or_else(|| format!("no node has the key `{key}`"))?;
        let node = frame.screen.node(index).ok_or_else(|| format!("no node has the key `{key}`"))?;
        if node.kind != Kind::Input {
            return Err(format!("the node `{key}` is a {}, not an input", crate::kind_name(node.kind)));
        }
        self.keyboard = None;
        let changed = self.focus_node(frame, Some(frame.anchor(index as usize, None)), |_| {});
        self.reflow(frame);
        Ok(changed)
    }

    pub fn multiline(&self) -> bool {
        self.focused.as_ref().is_some_and(|f| f.paragraph.is_some())
    }

    pub(crate) fn needs_reflow(&self) -> bool {
        self.focused.as_ref().and_then(|f| f.paragraph.as_ref()).is_some_and(|p| p.dirty)
    }

    pub(crate) fn reflow(&mut self, frame: &Frame<'_>) {
        let Some(field) = &mut self.focused else { return };
        let i = field.location.node;
        let Some(node) = frame.screen.nodes.get(i) else { return };
        if node.path != field.path || node.bind != field.bind || !Self::editable(frame, node) { return; }
        // A caret move can reveal a twin without triggering a focus remap.
        field.sync_line_mode(node.multiline);
        let Some(p) = &mut field.paragraph else { return };
        let laid = &frame.layout.nodes[i];
        if let Some(text) = laid.text {
            p.dirty = false;
            p.line = text.height / text.lines.max(1) as f32;
            p.cells.clear();
            p.mask = None;
            if !field.text.is_empty() && field.text == value(frame, node) {
                if field.text != node.text { p.mask = Some(node.text.to_owned()); }
                p.cells.extend_from_slice(laid.cells());
            }
        }
    }

    pub(super) fn editable(frame: &Frame<'_>, node: &inuit_core::Node<'_>) -> bool {
        node.kind == Kind::Input && !node.bind.is_empty()
            && !node.disabled && !inuit_scene::disabled(&frame.screen, node.parent)
    }

    fn focus_node(&mut self, frame: &Frame<'_>, location: Option<crate::links::Anchor>, leave: impl FnOnce(&mut Self)) -> bool {
        match location.filter(|a| Self::editable(frame, &frame.screen.nodes[a.node])) {
            Some(location) => {
                let input = &frame.screen.nodes[location.node];
                if self.focused.as_ref().is_some_and(|f| f.location == location && f.path == input.path && f.bind == input.bind) {
                    return false;
                }
                // Another input with the same binding also shows the preview
                // in this frame. Start its editor from the last confirmation.
                let text = match &self.focused {
                    Some(old) if old.bind == input.bind => old.confirmed.clone(),
                    _ => value(frame, input).to_owned(),
                };
                // Only now are we leaving the old editor. A tap on the same
                // field can still be followed by edits before the real switch.
                leave(self);
                self.focused = Some(Focused {
                    key: input.key.to_string(),
                    path: input.path.to_string(),
                    location,
                    bind: input.bind.to_string(),
                    selection: Selection::at(text.len()),
                    confirmed: text.clone(),
                    pending_change: false,
                    before_retry: None,
                    text,
                    arrows: ArrowOrder::Check,
                    marked: None,
                    paragraph: input.multiline.then(Paragraph::default),
                });
                true
            }
            None => {
                let changed = self.focused.is_some();
                leave(self);
                self.focused = None;
                changed
            }
        }
    }

    /// Does what a person did to the focused field, and gives the change it
    /// made to its text, when it made one.
    ///
    /// Text replaces the selection. A key moves the caret or removes a
    /// character. Marked text stands in the place of the selection until the
    /// input method confirms it or drops it, and a change is reported when the
    /// text it leaves is confirmed, not while it is being composed.
    ///
    /// The keyboard of a phone counts in UTF-16 units of the text: a
    /// [`Input::Replace`] puts its text in place of the range it names, and a
    /// [`Input::Select`] moves the selection and changes no text, and keeps a
    /// composition that holds the new selection; a selection outside it ends
    /// the composition. Selection snaps to whole graphemes. An explicit
    /// replacement can target a single scalar, such as a combining mark.
    pub fn apply(&mut self, input: &Input) -> Result<Option<Change>, String> {
        self.apply_key(input, false)
    }

    // Confirmed text changes produce a Change. For preedit, also distinguish
    // replacements of equal length without copying the field on every key.
    pub(super) fn edit_state(&self, input: &Input) -> impl PartialEq + use<> {
        self.focused.as_ref().map(|field| {
            let same_preedit = match (input, field.marked) {
                (Input::Marked { text, .. }, Some((start, end))) => field.text[start..end] == **text,
                _ => false,
            };
            (field.selection, field.marked, same_preedit)
        })
    }

    /// Skip separators, then cross one word in logical order. A command by
    /// itself can be a captured shortcut, so only a separate edit calls this.
    pub(crate) fn move_word(&mut self, to: Move, extend: bool) -> Option<Change> {
        let focused = self.focused.as_mut()?;
        if focused.marked.is_some() {
            focused.select_whole_graphemes();
        }
        if let Some(p) = &mut focused.paragraph {
            p.column = None;
        }
        let text = &focused.text;
        if let Some(binding) = inuit_inaug::edit() {
            let direction = match to {
                Move::Backward => 4,
                Move::Forward => 5,
                Move::Start => 2,
                Move::End => 3,
            };
            let selection = &mut focused.selection;
            // SAFETY: the text stays live and the two output offsets are disjoint.
            unsafe {
                (binding.move_caret)(
                    text.as_ptr(), text.len(), selection.caret, selection.anchor,
                    direction, usize::from(extend), &mut selection.caret, &mut selection.anchor,
                );
            }
            return focused.confirm();
        }
        let mut field = Field { text, selection: focused.selection };
        let mut in_word = false;
        loop {
            let next = edit::move_grapheme(&field, to, false);
            let (at, end) = (field.selection.caret, next.selection.caret);
            if at == end { break; }
            let word = text[at.min(end)..at.max(end)].chars().any(|ch| ch.is_alphanumeric() || ch == '_');
            if in_word && !word { break; }
            in_word = word;
            field = next;
        }
        let caret = field.selection.caret;
        let anchor = if extend { focused.selection.anchor } else { caret };
        focused.selection = Selection { caret, anchor };
        focused.confirm()
    }

    fn apply_key(&mut self, input: &Input, extend_row: bool) -> Result<Option<Change>, String> {
        let Some(focused) = self.focused.as_mut() else { return Ok(None) };
        let marked = focused.marked;
        if marked.is_some() && matches!(input, Input::Unmarked | Input::Key(Key::Backspace | Key::Delete | Key::Move { .. })) {
            focused.select_whole_graphemes();
        }
        if let Some(p) = &mut focused.paragraph {
            if let Input::Key(key @ (Key::Up | Key::Down)) = input {
                let at = focused.selection.caret;
                let (shown, byte) = match &p.mask {
                    Some(mask) => (mask, hidden_byte(&focused.text, at)),
                    None => (&focused.text, at),
                };
                let (x, top) = inuit_layout::field_position(shown, &p.cells, p.line, byte);
                let column = *p.column.get_or_insert(x);
                let row = if *key == Key::Up { top - p.line } else { top + p.line };
                let caret = p.hit(&focused.text, column, row);
                let anchor = if extend_row { focused.selection.anchor } else { caret };
                return Ok(focused.select(Selection { caret, anchor }));
            }
            p.column = None;
            if matches!(input, Input::Key(Key::Enter)) {
                return self.apply(&Input::Text("\n".into()));
            }
        }
        match input {
            Input::Text(text) | Input::Pasted(text) => {
                // Confirmed text replaces what was being composed, or else the
                // selection.
                if let Some((start, end)) = marked {
                    focused.selection = Selection { caret: end, anchor: start };
                }
                self.edit(move |field, scratch| edit::insert(field, text, scratch))?;
            }
            Input::Key(Key::Backspace) => self.edit(|field, scratch| edit::delete_grapheme(field, true, scratch))?,
            Input::Key(Key::Delete) => self.edit(|field, scratch| edit::delete_grapheme(field, false, scratch))?,
            Input::Key(Key::Move { to, extend }) => {
                let field = Field { text: &focused.text, selection: focused.selection };
                let mut stops = None;
                if focused.arrows == ArrowOrder::Check && matches!(to, Move::Backward | Move::Forward) {
                    if field.text.is_ascii() {
                        focused.arrows = ArrowOrder::Ascii;
                    } else {
                        stops = inuit_text::shaping::reordered_bytes(field.text);
                        if stops.is_none() { focused.arrows = ArrowOrder::Logical; }
                    }
                }
                focused.selection = if matches!(to, Move::Start | Move::End) || focused.arrows == ArrowOrder::Ascii {
                    edit::move_grapheme(&field, *to, *extend).selection
                } else if let Some(stops) = stops {
                    edit::move_visual(&field, *to, *extend, &stops).selection
                } else if !edit::is_grapheme_boundary(field.text, field.selection.caret) {
                    // A keyboard can leave a scalar offset between visual stops.
                    edit::move_caret(&field, *to, *extend).selection
                } else {
                    let mut next = edit::move_grapheme(&field, *to, false).selection;
                    if *extend { next.anchor = field.selection.anchor; }
                    next
                };
            }
            Input::Key(Key::SelectAll) => {
                let field = Field { text: &focused.text, selection: focused.selection };
                focused.selection = edit::select_all(&field).selection;
            }
            Input::Marked { text, selected } => {
                // The composed text takes the place of what was being composed
                // before it, or else of the selection, and the caret stands
                // where the input method has it inside that text.
                if let Some((start, end)) = marked {
                    focused.selection = Selection { caret: end, anchor: start };
                }
                let start = focused.selection.range().start;
                self.edit(move |field, scratch| edit::insert(field, text, scratch))?;
                let Some(focused) = self.focused.as_mut() else { return Ok(None) };
                let at = |units: usize| utf8_offset(&focused.text[start..start + text.len()], units);
                focused.selection = Selection { caret: start + at(selected.start), anchor: start + at(selected.end) };
                focused.marked = Some((start, start + text.len()));
                return Ok(None);
            }
            Input::Unmarked => {}
            Input::Replace { range, text } => {
                // The keyboard counts the range in UTF-16 units of the text as
                // it stands, and says which characters go, whatever is selected.
                let (start, end) = (scalar_offset(&focused.text, range.start), scalar_offset(&focused.text, range.end));
                self.edit(move |field, scratch| {
                    edit::insert(&Field { text: field.text, selection: Selection { caret: start, anchor: end } }, text, scratch)
                })?;
            }
            Input::Select { caret, anchor } => {
                let text = &focused.text;
                let caret = scalar_offset(text, *caret);
                let anchor = scalar_offset(text, *anchor);
                // The IME counts inside its own text, even when that text joins
                // a grapheme on either side of the marked range.
                if let Some((start, end)) = marked && start <= caret.min(anchor) && caret.max(anchor) <= end {
                    let at = |byte| start + edit::grapheme_boundary(&text[start..end], byte - start);
                    focused.selection = Selection { caret: at(caret), anchor: at(anchor) };
                    return Ok(None);
                }
                focused.selection = Selection { caret: edit::grapheme_boundary(text, caret), anchor: edit::grapheme_boundary(text, anchor) };
            }
            Input::Key(Key::Enter | Key::Escape | Key::Tab | Key::BackTab | Key::Up | Key::Down | Key::Command(_) | Key::Modifier { .. })
            | Input::PressDown(..) | Input::PressUp(..)
            | Input::Tap(..) | Input::Drag(..) | Input::Hover(_) | Input::Scroll { .. } | Input::FingerScroll { .. } => {
                return Ok(None)
            }
        }
        Ok(self.focused.as_mut().and_then(Focused::confirm))
    }

    /// Runs an edit of the core on the focused field and keeps what it gives.
    fn edit(&mut self, mut change: impl for<'a> FnMut(&Field<'_>, &mut Scratch<'a>) -> Result<Field<'a>, inuit_core::scratch::Full>) -> Result<(), String> {
        let mut scratch = std::mem::take(&mut self.scratch);
        scratch.resize(scratch.len().max(4096), 0);
        let after = loop {
            let Some(focused) = self.focused.as_ref() else {
                self.scratch = scratch;
                return Ok(());
            };
            let result = {
                let field = Field { text: &focused.text, selection: focused.selection };
                let mut arena = Scratch::new(&mut scratch);
                change(&field, &mut arena)

            };
            match result {
                Ok(after) => break (after.text.to_string(), after.selection),
                // The arena was too small for the new text; it grows and the
                // edit runs again.
                Err(full) => scratch.resize(full.needed.max(scratch.len() * 2), 0),
            }
        };
        let focused = self.focused.as_mut().expect("a field is focused");
        if let Some(p) = &mut focused.paragraph {
            p.dirty |= focused.text != after.0;
        }
        (focused.text, focused.selection) = after;
        focused.arrows = ArrowOrder::Check;
        focused.select_whole_graphemes();
        self.scratch = scratch;
        Ok(())
    }

    /// A keyboard may place its caret outside the text it is still composing.
    pub(crate) fn offset_caret(&mut self, delta: isize) {
        let Some(field) = &mut self.focused else { return };
        let at = units(&field.text, field.selection.caret).saturating_add_signed(delta);
        if let Some(p) = &mut field.paragraph { p.column = None; }
        field.selection = Selection::at(utf8_offset(&field.text, at));
    }

    /// Keep both the selection and any composition. Delete only whole scalars
    /// that fit the budget on each side, even when counted in UTF-16 units.
    pub(crate) fn delete_surrounding(&mut self, before: usize, after: usize, code_points: bool) -> Option<Change> {
        let field = self.focused.as_mut()?;
        let mut keep = field.selection.range();
        if let Some((start, end)) = field.marked {
            keep.start = keep.start.min(start);
            keep.end = keep.end.max(end);
        }
        let fits = |mut left: usize| move |ch: &char| {
            let width = if code_points { 1 } else { ch.len_utf16() };
            if left < width { return false; }
            left -= width;
            true
        };
        let left: usize = field.text[..keep.start].chars().rev().take_while(fits(before)).map(char::len_utf8).sum();
        let right: usize = field.text[keep.end..].chars().take_while(fits(after)).map(char::len_utf8).sum();
        if left == 0 && right == 0 { return None; }
        field.text.replace_range(keep.end..keep.end + right, "");
        field.text.replace_range(keep.start - left..keep.start, "");
        field.arrows = ArrowOrder::Check;
        field.selection.anchor -= left;
        field.selection.caret -= left;
        if let Some(p) = &mut field.paragraph { p.column = None; }
        if let Some((start, end)) = &mut field.marked {
            *start -= left;
            *end -= left;
            return None;
        }
        field.confirm()
    }

    /// The state of the field that has the focus, for a keyboard, with its
    /// positions in UTF-16 units of its text. `None` when no field has the
    /// focus.
    pub fn field(&self) -> Option<inuit_window::Field> {
        self.focused.as_ref().map(|focused| inuit_window::Field {
            text: focused.text.clone(),
            caret: units(&focused.text, focused.selection.caret),
            anchor: units(&focused.text, focused.selection.anchor),
            marked: focused.marked.map(|(start, end)| (units(&focused.text, start), units(&focused.text, end))),
        })
    }

    /// Keep only confirmed edits in the application data across focus changes.
    pub(crate) fn bind_confirmed(&self, context: &mut Value) {
        if let Some(field) = &self.focused {
            set_path(context, &field.bind, Value::String(field.confirmed.clone()));
        }
    }

    /// Writes the state of the focused field into the context that binds the
    /// screen: its text at its binding, so that every node bound to the same
    /// value shows it, and its caret under `inuit.fields`, where the reader of
    /// the core looks for it. Nothing is left under `inuit.fields` when no
    /// field has the focus.
    pub fn bind(&self, context: &mut Value) {
        if let Some(fields) = fields_of(context) {
            // Only the field that has the focus has an entry.
            fields.clear();
        }
        let Some(focused) = &self.focused else { return };
        if !focused.bind.is_empty() {
            set_path(context, &focused.bind, Value::String(focused.text.clone()));
        }
        let mut state = json!({ "caret": focused.selection.caret, "anchor": focused.selection.anchor });
        if let Some((start, end)) = focused.marked {
            state["marked"] = json!([start, end]);
        }
        if let Some(fields) = fields_of(context) {
            fields.insert(focused.key.clone(), state);
        }
    }
}

impl Focused {
    fn sync_line_mode(&mut self, multiline: bool) {
        if self.paragraph.is_some() != multiline {
            self.paragraph = multiline.then(Paragraph::default);
        }
    }

    // A commit can join neighbouring characters. Put a lone caret after the
    // join, or include the whole joined grapheme in a nonempty selection.
    fn select_whole_graphemes(&mut self) {
        let range = self.selection.range();
        let mut end = range.end;
        if edit::grapheme_boundary(&self.text, end) != end {
            let field = Field { text: &self.text, selection: Selection::at(end) };
            end = edit::move_grapheme(&field, Move::Forward, false).selection.caret;
        }
        let start = if range.is_empty() { end } else { edit::grapheme_boundary(&self.text, range.start) };
        self.selection = if self.selection.caret < self.selection.anchor {
            Selection { caret: start, anchor: end }
        } else {
            Selection { caret: end, anchor: start }
        };
    }

    fn select(&mut self, selection: Selection) -> Option<Change> {
        self.selection = selection;
        let range = selection.range();
        if self.marked.is_some_and(|(start, end)| start <= range.start && range.end <= end) {
            return None;
        }
        self.confirm()
    }

    fn confirm(&mut self) -> Option<Change> {
        self.marked = None;
        (self.text != self.confirmed).then(|| {
            self.confirmed.clone_from(&self.text);
            self.pending_change = true;
            Change { key: self.key.clone(), path: self.path.clone(), value: self.text.clone() }
        })
    }
}

/// How many UTF-16 units the first `byte` bytes of a text take. A byte that
/// does not start a character in the text counts the whole text.
fn units(text: &str, byte: usize) -> usize {
    text.get(..byte).unwrap_or(text).encode_utf16().count()
}

/// The states of the fields the context holds, under `inuit.fields`, made when
/// the context has none yet.
fn fields_of(context: &mut Value) -> Option<&mut serde_json::Map<String, Value>> {
    let object = context.as_object_mut()?;
    let inuit = object.entry("inuit".to_string()).or_insert_with(|| json!({ "fields": {} }));
    if !inuit.is_object() {
        *inuit = json!({ "fields": {} });
    }
    inuit.as_object_mut()?.entry("fields").or_insert_with(|| json!({})).as_object_mut()
}

/// The byte offset in `text` of the `units`-th UTF-16 unit of it, or the end of
/// the text. The system counts positions in UTF-16 units. A position inside a
/// character, such as the second of the two units a smiley takes, is the start
/// of that character.
fn utf8_offset(text: &str, units: usize) -> usize {
    edit::grapheme_boundary(text, scalar_offset(text, units))
}

/// Writes `value` into the context at a binding such as `items[1].label`.
fn set_path(context: &mut Value, binding: &str, value: Value) {
    // Check the whole path before creating any missing objects.
    let Some(steps) = binding.split('.').map(inuit_core::lower::parse_step).collect::<Option<Vec<_>>>() else { return };
    let mut at = context;
    for (position, &(name, index)) in steps.iter().enumerate() {
        let last = position + 1 == steps.len();
        if !name.is_empty() {
            let field = at.as_object_mut().and_then(|fields| {
                let field = fields.entry(name.to_string()).or_insert(Value::Null);
                if !field.is_object() && !field.is_array() && !(last || index.is_some()) {
                    *field = json!({});
                }
                Some(field)
            });
            let Some(field) = field else { return };
            at = field;
        }
        if let Some(index) = index {
            let Some(item) = at.as_array_mut().and_then(|items| items.get_mut(index)) else { return };
            at = item;
        }
    }
    *at = value;
}

/// The JSON line a change of a field's text prints.
///
/// The line has the shape of the line a tap prints: `type` names what happened,
/// a field of the same name holds what it carries, and `key` and `path` say
/// which node it happened to. Each line holds one JSON object with sorted keys and an
/// `id` that is new for each message.
pub fn change_line(change: &Change, id: &str) -> Value {
    json!({ "type": "change", "change": change.value, "key": change.key, "path": change.path, "id": id })
}

/// The keys a program is told about by name: the keys that give no text of
/// their own, which belong to the host rather than to the text editor.
const COMMANDS: [(&str, Key); 8] = [
    ("enter", Key::Enter), ("escape", Key::Escape), ("tab", Key::Tab),
    ("shift+tab", Key::BackTab),
    ("up", Key::Up), ("down", Key::Down),
    ("left", Key::Move { to: Move::Backward, extend: false }),
    ("right", Key::Move { to: Move::Forward, extend: false }),
];

fn shortcut(mut name: &str) -> Option<String> {
    let (mut ctrl, mut alt, mut shift, mut cmd) = (false, false, false, false);
    while name != "+" && let Some((part, rest)) = name.split_once('+') {
        match part {
            "ctrl" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "cmd" | "command" => cmd = true,
            _ => return None,
        }
        name = rest;
    }
    (!name.is_empty() && (ctrl || alt || cmd)).then(|| Key::chord(name, ctrl, alt, shift, cmd))
}

pub(crate) fn word_motion(name: &str) -> Option<(Move, bool)> {
    match name {
        "alt+left" => Some((Move::Backward, false)),
        "alt+right" => Some((Move::Forward, false)),
        "alt+shift+left" => Some((Move::Backward, true)),
        "alt+shift+right" => Some((Move::Forward, true)),
        _ => None,
    }
}

pub fn command_line(name: &str) -> Option<Value> {
    if let Some(chord) = shortcut(name) {
        return key_line(&Key::Command(Chord::named(chord)));
    }
    let (_, key) = COMMANDS.iter().find(|(command, _)| *command == name)?;
    key_line(key)
}

/// Direct frame input has no native key down. Use the key or single typed
/// character, leaving paste, composition and pointer events alone.
pub(crate) fn captured_line(input: &Input) -> Option<Value> {
    let name = match input {
        Input::Text(text) if text == " " => "space".to_owned(),
        Input::Text(text) if text.chars().count() == 1 => text.to_lowercase(),
        Input::Key(Key::Backspace) => "backspace".to_owned(),
        Input::Key(Key::Delete) => "delete".to_owned(),
        Input::Key(Key::SelectAll) => "cmd+a".to_owned(),
        Input::Key(Key::Move { to, extend }) => {
            let left = matches!(to, Move::Backward | Move::Start);
            let command = matches!(to, Move::Start | Move::End);
            Key::chord(if left { "left" } else { "right" }, false, false, *extend, command)
        }
        // A modifier alone does not end a capture of a key: it is reported
        // and the capture goes on.
        Input::Key(Key::Modifier { .. }) => return None,
        Input::Key(key) => return key_line(key),
        _ => return None,
    };
    key_line(&Key::Command(Chord::named(name)))
}

/// The line for a key that is not text. An arrow is named the same whether
/// Shift extends the selection or not. A modifier pressed or released on its
/// own is an event of its own, which changes no text.
///
/// The line names the key by its place on the keyboard as well, when it has
/// such a name, so that a program keeps a shortcut through a change of
/// keyboard layout. A key that a script names, or that has no other name than
/// its place, has the same name by its place.
pub(crate) fn key_line(key: &Key) -> Option<Value> {
    if let Key::Command(chord) = key {
        return Some(key_line_of(&chord.name, chord.physical.as_deref()));
    }
    if let Key::Modifier { modifier, pressed } = key {
        return Some(json!({ "type": "modifier", "modifier": modifier, "pressed": pressed }));
    }
    let (name, _) = COMMANDS.iter().find(|(_, command)| match (command, key) {
        (Key::Move { to, .. }, Key::Move { to: other, .. }) => to == other,
        _ => *command == *key,
    })?;
    Some(key_line_of(name, Some(name)))
}

/// The line of a key: its name, and the name of its place on the keyboard
/// when the key has one.
fn key_line_of(name: &str, physical: Option<&str>) -> Value {
    let mut line = json!({ "type": "key", "key": name });
    if let Some(physical) = physical {
        line["physical"] = json!(physical);
    }
    line
}

/// Replays one step of a script that types into a field, and gives the change
/// it made, when it made one.
///
/// A step names the input by its key and does one of three things: `"type"`
/// puts its text in the field, `"press"` presses a key, written as `backspace`,
/// `delete`, `up`, `down`, `left`, `right` or `a` with `ctrl`, `alt`, `shift`, `cmd` or
/// `command` joined by `+`, such as `shift+left`, and `"paste"` puts its text in the field from
/// the clipboard. The step gives the field the focus first, as a click on it
/// would.
pub fn replay(frame: &Frame<'_>, fields: &mut Fields, step: &Value) -> Result<Option<Change>, String> {
    match step.get("key").and_then(Value::as_str) {
        Some(key) => fields.focus_key(frame, key)?,
        // A step that names no field edits the input that has the focus of the keyboard.
        None => {
            let Some(anchor) = fields.anchor().filter(|a| frame.screen.nodes.get(a.node).is_some_and(|node| {
                node.kind == Kind::Input && Some(node.path) == fields.focused_path() && Some(node.bind) == fields.binding()
            })) else {
                return Err(format!("a step that types names the field by its key: {step}"));
            };
            fields.focus_node(frame, Some(anchor), |_| {})
        }
    };
    let text = |name: &str| step.get(name).and_then(Value::as_str).map(str::to_string);
    if let Some(text) = text("type") {
        return fields.apply(&Input::Text(text));
    }
    if let Some(text) = text("paste") {
        return fields.apply(&Input::Pasted(text));
    }
    let Some(press) = step.get("press").and_then(Value::as_str) else {
        return Err(format!("a step that types says `type`, `press` or `paste`: {step}"));
    };
    let chord = shortcut(press);
    let name = chord.as_deref().unwrap_or(press);
    if let Some((to, extend)) = word_motion(name) {
        return Ok(fields.move_word(to, extend));
    }
    let extend = name.starts_with("shift+");
    let key = match name.strip_prefix("shift+").unwrap_or(name) {
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        // Space is a character of the text, not a key the host keeps alone.
        "space" => return fields.apply(&Input::Text(" ".into())),
        "up" => Key::Up,
        "down" => Key::Down,
        "enter" => Key::Enter,
        "escape" => return Ok(None),
        "cmd+a" | "cmd+select-all" if !extend => Key::SelectAll,
        "cmd+left" | "cmd+up" => Key::Move { to: Move::Start, extend },
        "cmd+right" | "cmd+down" => Key::Move { to: Move::End, extend },
        "left" => Key::Move { to: Move::Backward, extend },
        "right" => Key::Move { to: Move::Forward, extend },
        _ if chord.is_some() => return Ok(None),
        _ => return Err(format!("`{press}` is not a key a script can press")),
    };
    fields.reflow(frame);
    fields.apply_key(&Input::Key(key), extend)
}

/// A new identifier for a message: four random words in the shape of a UUID,
/// as the iOS companion makes them.
pub fn new_id() -> Result<String, String> {
    let mut bytes = random_bytes()?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let text: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    Ok(format!("{}-{}-{}-{}-{}", &text[..8], &text[8..12], &text[12..16], &text[16..20], &text[20..]))
}

/// Sixteen random bytes of the system, read from the device every Unix system has.
#[cfg(not(windows))]
fn random_bytes() -> Result<[u8; 16], String> {
    use std::io::Read;
    let mut bytes = [0u8; 16];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut file| file.read_exact(&mut bytes))
        .map_err(|error| error.to_string())?;
    Ok(bytes)
}

/// Sixteen random bytes of Windows, from the generator of the system.
#[cfg(windows)]
fn random_bytes() -> Result<[u8; 16], String> {
    #[link(name = "bcrypt")]
    unsafe extern "system" {
        fn BCryptGenRandom(algorithm: *mut core::ffi::c_void, buffer: *mut u8, len: u32, flags: u32) -> i32;
    }
    // The flag names the generator the system prefers, which needs no handle.
    const SYSTEM_PREFERRED: u32 = 0x2;
    let mut bytes = [0u8; 16];
    // SAFETY: the buffer is valid for as many bytes of writing as it is long,
    // and a null handle is what the flag asks for.
    let status = unsafe { BCryptGenRandom(core::ptr::null_mut(), bytes.as_mut_ptr(), bytes.len() as u32, SYSTEM_PREFERRED) };
    if status < 0 {
        return Err(format!("Windows gave no random bytes: {status:#x}"));
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bad_index_leaves_the_context_untouched() {
        let original = json!({ "query": "files", "rows": [["first", "second"]] });
        let mut context = original.clone();
        for binding in ["query[bad]", "missing.query[bad]", "query.nested[bad]"] {
            set_path(&mut context, binding, json!("changed"));
            assert_eq!(context, original);
        }
        set_path(&mut context, "rows[0].1", json!("changed"));
        assert_eq!(context["rows"], json!([["first", "changed"]]));
        context["groups"] = json!([{}, { "tags": [{ "name": "old" }] }]);
        set_path(&mut context, "groups[1].tags[0].name", json!("new"));
        assert_eq!(context["groups"][1]["tags"][0]["name"], "new");
    }

    #[test]
    fn a_value_is_written_along_a_binding() {
        let mut context = json!({ "items": [{ "label": "One" }], "query": "files" });
        set_path(&mut context, "items[1].label", json!("Two"));
        set_path(&mut context, "items.0.label", json!("Zero"));
        set_path(&mut context, "query", json!("x"));
        set_path(&mut context, "missing.deep", json!(1));
        assert_eq!(context, json!({ "items": [{ "label": "Zero" }], "query": "x", "missing": { "deep": 1 } }), "a position past a list is left alone");
        set_path(&mut context, "new.field", json!(2));
        assert_eq!(context["new"]["field"], 2);
    }

    #[test]
    fn utf16_positions_become_bytes_and_ids_differ() {
        assert_eq!(utf8_offset("你a", 1), 3);
        assert_eq!(utf8_offset("a", 9), 1);
        assert_eq!(utf8_offset("a😀b", 2), 1, "the second unit of a smiley is inside it, so it is the start of the smiley");
        assert_eq!(utf8_offset("a😀b", 3), 5);
        assert_ne!(new_id().unwrap(), new_id().unwrap());
    }

    #[test]
    fn a_change_is_one_sorted_line() {
        let change = Change { key: "#3".into(), path: "screen/#3".into(), value: "files".into() };
        assert_eq!(change_line(&change, "id-1").to_string(), r##"{"change":"files","id":"id-1","key":"#3","path":"screen/#3","type":"change"}"##);
    }
}
