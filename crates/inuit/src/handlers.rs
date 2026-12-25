//! Declarations belong to one live screen. Only the compiled program decides
//! which export a node names and whether a ticket is still callable.
use super::{Screen, ScreenHandle};
use std::sync::atomic::{AtomicUsize, Ordering};

/// An exact event name, its export and an optional literal (including "").
pub struct HandlerBinding {
    pub event: &'static str,
    pub export: &'static str,
    pub argument: Option<&'static str>,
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

/// Immutable declarations and mutable callbacks for `ScreenFrames::with_handlers`.
pub struct Handlers {
    api: &'static inuit_inaug::HandlerApi,
    state: [usize; 4],
    bindings: Vec<[usize; 6]>,
    arguments: Vec<Option<&'static str>>,
    exports: Vec<[usize; 4]>,
    callbacks: Vec<Handler>,
    rows: Vec<[usize; 2]>,
    pending: Vec<[usize; 4]>,
    deferred: Option<Box<dyn FnMut(HandlerTicket)>>,
}

fn events<'a>(screen: &'a Screen<'_>) -> impl Iterator<Item = &'a str> {
    screen.nodes.iter().flat_map(|n| std::iter::once(n.event)
        .chain(n.inline.iter().filter_map(|run| run.link.map(|link| link.event))))
        .filter(|s| !s.is_empty())
}

impl Handlers {
    /// Requires a hosted build with `inaug/input/handler.in` linked. Each
    /// layout checks all nonempty events before input or presentation.
    pub fn new(bindings: &[HandlerBinding], exports: Vec<(&'static str, Handler)>) -> Result<Self, String> {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let api = inuit_inaug::handler().ok_or("Inauguration handlers unavailable")?;
        let id = NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |id|
            (id <= isize::MAX as usize).then_some(id + 1)).map_err(|_| "handler program IDs exhausted")?;
        let (bindings, arguments) = bindings.iter().map(|b| {
            let (text, len) = b.argument.map_or((0, 0), |s| (s.as_ptr() as usize, s.len()));
            ([b.event.as_ptr() as usize, b.event.len(), b.export.as_ptr() as usize, b.export.len(), text, len], b.argument)
        }).unzip();
        let (exports, callbacks) = exports.into_iter().enumerate().map(|(i, (name, callback))| {
            let arity = usize::from(matches!(callback, Handler::Text(_)));
            ([name.as_ptr() as usize, name.len(), arity, i + 1], callback)
        }).unzip();
        Ok(Self { api, state: [id, 0, 0, 0], bindings, arguments, exports, callbacks,
            rows: Vec::new(), pending: Vec::new(), deferred: None })
    }

    /// Queue a ticket instead of calling immediately. Dispatch it on the
    /// same screen before the next layout or redraw. Each activation in
    /// the batch has its own single-use ticket.
    pub fn defer(mut self, queue: impl FnMut(HandlerTicket) + 'static) -> Self {
        self.deferred = Some(Box::new(queue));
        self
    }

    pub(super) fn begin(&mut self) -> Result<(), String> {
        self.pending.clear();
        if (self.api.begin)(&mut self.state) != 0 { return Err("handler generation exhausted".into()); }
        Ok(())
    }

    pub(super) fn bind(&mut self, screen: &Screen<'_>) -> Result<(), String> {
        self.rows.clear();
        self.rows.extend(events(screen).map(|s| [s.as_ptr() as usize, s.len()]));
        let table = [self.bindings.as_ptr() as usize, self.bindings.len(), self.exports.as_ptr() as usize, self.exports.len()];
        // SAFETY: declarations borrow static text. The live screen lends the
        // event bytes until bind replaces the spans with numeric pairs.
        let code = unsafe { (self.api.bind)(&mut self.state, &table, self.rows.as_mut_ptr(), self.rows.len()) };
        let reason = match code {
            0 => return Ok(()),
            -1 => "missing handler binding or export",
            -2 => "duplicate handler binding or export",
            -3 => "handler signature mismatch",
            _ => return Err("stale handler frame".into()),
        };
        let name = events(screen).nth(self.state[3]).unwrap_or_default();
        Err(format!("{reason} for event `{name}`"))
    }

    pub(super) fn replace(&mut self, screen: &Screen<'_>) -> Result<(), String> {
        // A pending ticket depends only on state and the immutable tables.
        // Scratch rows are rebuilt before the next input, even on rollback.
        let current = self.state;
        let pending = std::mem::take(&mut self.pending);
        if let Err(error) = self.begin().and_then(|()| self.bind(screen)) {
            self.state = current;
            self.pending = pending;
            return Err(error);
        }
        Ok(())
    }

    pub(super) fn activate(&mut self, screen: &Screen<'_>, event: &str, handle: &ScreenHandle) -> Result<(), String> {
        let hit = events(screen).position(|s| s == event).ok_or("missing handler event")?;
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
        match &mut self.callbacks[slot as usize / 4] {
            Handler::Action(call) => call(handle),
            Handler::Text(call) => call(handle, self.arguments[(ticket.0[2] - 1) / 6].expect("checked text signature")),
        }
        Ok(())
    }
}
