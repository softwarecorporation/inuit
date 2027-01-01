//! Declarations belong to one live screen. Only the compiled program decides
//! which export a node names and whether a ticket is still callable.
use super::{Screen, ScreenHandle};
use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};

/// An exact event name, its export and an optional literal (including "").
#[derive(Clone, Copy)]
pub struct HandlerBinding<S = &'static str> {
    pub event: S,
    pub export: S,
    pub argument: Option<S>,
}

/// Only the host supplies code. The template cannot select an address or
/// manufacture an argument by embedding punctuation in an event name.
/// Each callback receives the current document's handle, even after replacement.
pub enum Handler {
    Action(Box<dyn FnMut(&ScreenHandle)>),
    Text(Box<dyn FnMut(&ScreenHandle, &str)>),
}

/// A single pending activation, scoped to one program and generation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HandlerTicket([usize; 3]);

// A confirmed edit may force several layouts inside show. Keep its checked
// target, not a ticket from a generation that is about to be retired.
#[derive(Clone, PartialEq)]
pub(super) struct DeferredEdit {
    control: super::reader::EditorKey,
    path: String,
    field: String,
    kind: &'static str,
    binding: [usize; 2],
}

/// Immutable declarations and mutable callbacks for `ScreenFrames::with_handlers`.
pub struct Handlers {
    api: &'static inuit_inaug::HandlerApi,
    state: [usize; 4],
    bindings: Vec<[usize; 6]>,
    declarations: Vec<HandlerBinding<Cow<'static, str>>>,
    exports: Vec<[usize; 4]>,
    callbacks: Vec<(Cow<'static, str>, Handler)>,
    rows: Vec<[usize; 2]>,
    // Identity and bound row for each edit event. Immediate keyboard input can
    // arrive after the frame's borrowed strings have gone away.
    edits: Vec<(usize, DeferredEdit, usize)>,
    bound: bool,
    pending: Vec<[usize; 4]>,
    deferred: Option<Box<dyn FnMut(HandlerTicket)>>,
}

fn events<'a>(screen: &'a Screen<'_>) -> impl Iterator<Item = (usize, &'static str, &'a str)> {
    screen.nodes.iter().enumerate().flat_map(|(i, n)| {
        let clicks = std::iter::once(n.event)
            .chain(n.inline.iter().filter_map(|run| run.link.map(|link| link.event)))
            .map(move |name| (i, "click", name));
        let [input, change] = n.semantics.map_or(["", ""], |s| s.edit_events);
        clicks.chain([(i, "input", input), (i, "change", change)])
    }).filter(|(_, _, name)| !name.is_empty())
}

impl Handlers {
    /// Requires a hosted build with `inaug/input/handler.in` linked. Each
    /// layout checks all nonempty events before input or presentation.
    pub fn new(bindings: &[HandlerBinding], exports: Vec<(&'static str, Handler)>) -> Result<Self, String> {
        Self::build(bindings.iter().copied(), exports)
    }

    /// Take ownership of declarations copied from a language binding. No
    /// caller-owned string or native buffer is needed after registration.
    pub fn from_owned(declarations: Vec<HandlerBinding<String>>, callbacks: Vec<(String, Handler)>) -> Result<Self, String> {
        Self::build(declarations.into_iter(), callbacks)
    }

    fn build<S: Into<Cow<'static, str>>>(
        bindings: impl Iterator<Item = HandlerBinding<S>>, exports: Vec<(S, Handler)>,
    ) -> Result<Self, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let api = inuit_inaug::sorted_handler().ok_or("Inauguration handlers unavailable")?;
        let id = NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |id|
            (id <= isize::MAX as usize).then_some(id + 1)).map_err(|_| "handler program IDs exhausted")?;
        let mut declarations: Vec<HandlerBinding<Cow<'static, str>>> = bindings.map(|b| HandlerBinding {
            event: b.event.into(), export: b.export.into(), argument: b.argument.map(Into::into),
        }).collect();
        let callbacks: Vec<(Cow<'static, str>, Handler)> = exports.into_iter()
            .map(|(name, call)| (name.into(), call)).collect();
        // Match handler-order in handler.in. Move literals with their events,
        // but sort only the export rows so callbacks stay in registration order.
        fn by_name(a: &str, b: &str) -> std::cmp::Ordering {
            (a.len(), a).cmp(&(b.len(), b))
        }
        declarations.sort_unstable_by(|a, b| by_name(&a.event, &b.event));
        let bindings = declarations.iter().map(|b| {
            let (text, len) = b.argument.as_ref().map_or((0, 0), |s| (s.as_ptr() as usize, s.len()));
            [b.event.as_ptr() as usize, b.event.len(), b.export.as_ptr() as usize, b.export.len(), text, len]
        }).collect();
        let mut exports: Vec<_> = callbacks.iter().enumerate().map(|(i, (name, callback))| {
            let arity = usize::from(matches!(callback, Handler::Text(_)));
            [name.as_ptr() as usize, name.len(), arity, i + 1]
        }).collect();
        exports.sort_unstable_by(|a, b| by_name(&callbacks[a[3] - 1].0, &callbacks[b[3] - 1].0));
        Ok(Self { api, state: [id, 0, 0, 0], bindings, declarations, exports, callbacks,
            rows: Vec::new(), edits: Vec::new(), bound: false, pending: Vec::new(), deferred: None })
    }

    /// Queue a ticket instead of calling immediately. Dispatch it on the
    /// same screen before the next layout or redraw. Each activation in
    /// the batch has its own single-use ticket.
    pub fn defer(mut self, queue: impl FnMut(HandlerTicket) + 'static) -> Self {
        self.deferred = Some(Box::new(queue));
        self
    }

    pub(super) fn retire(&mut self) -> Result<(), String> {
        self.pending.clear();
        if (self.api.begin)(&mut self.state) != 0 { return Err("handler generation exhausted".into()); }
        Ok(())
    }

    pub(super) fn begin(&mut self) -> Result<(), String> {
        self.bound = false;
        self.retire()
    }

    pub(super) fn check_bound(&self) -> Result<(), String> {
        self.bound.then_some(()).ok_or_else(|| "stale handler frame".into())
    }

    pub(super) fn bind(&mut self, screen: &Screen<'_>, ids: Option<&super::reader::Readers>) -> Result<(), String> {
        self.rows.clear();
        self.edits.clear();
        for (_, _, name) in events(screen) {
            self.rows.push([name.as_ptr() as usize, name.len()]);
        }
        let table = [self.bindings.as_ptr() as usize, self.bindings.len(), self.exports.as_ptr() as usize, self.exports.len()];
        // SAFETY: retained names and literals are immutable. The live screen
        // lends the event bytes until bind replaces the spans with numeric pairs.
        let code = unsafe { (self.api.bind)(&mut self.state, &table, self.rows.as_mut_ptr(), self.rows.len()) };
        let reason = match code {
            0 => {
                for (row, (index, kind, _)) in events(screen).enumerate() {
                    if kind == "click" { continue; }
                    let node = &screen.nodes[index];
                    if node.bind.is_empty() || node.disabled || inuit_scene::disabled(screen, node.parent) { continue; }
                    // Compilation validates names before there is a live focus target.
                    let Some(ids) = ids else { continue };
                    let control = ids.editor(index).ok_or("missing edit control identity")?;
                    self.edits.push((index, DeferredEdit {
                        control,
                        path: node.path.to_owned(), field: node.bind.to_owned(), kind, binding: self.rows[row],
                    }, row));
                }
                self.bound = true;
                return Ok(());
            }
            -1 => "missing handler binding or export",
            -2 => "duplicate handler binding or export",
            -3 => "handler signature mismatch",
            _ => return Err("stale handler frame".into()),
        };
        let (node, kind, name) = events(screen).nth(self.state[3]).ok_or("invalid handler row")?;
        Err(format!("{reason} for @{kind} event `{name}` on `{}`", screen.nodes[node].path))
    }

    pub(super) fn replace(&mut self, screen: &Screen<'_>) -> Result<(), String> {
        // Immediate edits still use the previous rows after a failed replacement.
        let current = self.state;
        let bound = self.bound;
        let pending = std::mem::take(&mut self.pending);
        let rows = std::mem::take(&mut self.rows);
        let edits = std::mem::take(&mut self.edits);
        if let Err(error) = self.begin().and_then(|()| self.bind(screen, None)) {
            self.state = current;
            self.bound = bound;
            self.pending = pending;
            self.rows = rows;
            self.edits = edits;
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn activate(&mut self, screen: &Screen<'_>, event: &str, handle: &ScreenHandle) -> Result<(), String> {
        let hit = events(screen).position(|(_, kind, s)| kind == "click" && s == event).ok_or("missing handler event")?;
        self.activate_row(hit, handle)
    }

    pub(super) fn edit(&mut self, index: usize, path: &str, field: &str, handle: &ScreenHandle, mut batch: Option<&mut Vec<DeferredEdit>>) -> Result<bool, String> {
        let mut handled = false;
        for kind in ["input", "change"] {
            let mut matches = self.edits.iter().filter(|(node, edit, _)| *node == index && edit.path == path && edit.field == field && edit.kind == kind);
            let Some((_, edit, row)) = matches.next() else { continue };
            if matches.next().is_some() { return Err(format!("ambiguous @{kind} target on `{path}`")); }
            if self.deferred.is_some() && let Some(batch) = &mut batch {
                batch.push(edit.clone());
            } else {
                self.activate_row(*row, handle)?;
            }
            handled = true;
        }
        Ok(handled)
    }

    pub(super) fn finish_edits(&mut self, batch: Vec<DeferredEdit>, handle: &ScreenHandle) -> Result<(), String> {
        for edit in batch {
            let mut matches = self.edits.iter().filter(|(_, target, _)| *target == edit);
            if let Some((_, _, row)) = matches.next() && matches.next().is_none() {
                self.activate_row(*row, handle)?;
            }
        }
        Ok(())
    }

    fn activate_row(&mut self, hit: usize, handle: &ScreenHandle) -> Result<(), String> {
        self.check_bound()?;
        let mut ticket = HandlerTicket([0; 3]);
        // SAFETY: rows still hold exactly the pairs bound for this screen.
        let code = unsafe {
            (self.api.activate)(&mut self.state, self.rows.as_ptr(), self.rows.len(), hit as isize, &mut ticket.0)
        };
        if code != 1 { return Err("invalid handler target".into()); }
        if let Some(queue) = &mut self.deferred {
            self.pending.push(self.state);
            queue(ticket);
            Ok(())
        } else {
            self.dispatch(ticket, handle)
        }
    }

    pub(super) fn dispatch(&mut self, ticket: HandlerTicket, handle: &ScreenHandle) -> Result<(), String> {
        // Each activation advances the generation once. Spent entries stay
        // in place until begin, so tickets can arrive in any order.
        let state = if self.deferred.is_some() {
            let first = self.pending.first().ok_or("stale handler ticket")?[1];
            self.pending.get_mut(ticket.0[1].wrapping_sub(first)).ok_or("stale handler ticket")?
        } else {
            &mut self.state
        };
        let slot = (self.api.take)(state, &ticket.0);
        if slot < 0 { return Err("stale handler ticket".into()); }
        let callback = self.exports[slot as usize / 4][3] - 1;
        match &mut self.callbacks[callback].1 {
            Handler::Action(call) => call(handle),
            Handler::Text(call) => call(handle, self.declarations[(ticket.0[2] - 1) / 6].argument.as_deref().expect("checked text signature")),
        }
        Ok(())
    }
}
