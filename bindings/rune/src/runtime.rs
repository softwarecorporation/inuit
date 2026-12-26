use super::{
    AppSpec, Cx, Env, FocusOrder, FocusRequest, Key, KeyEvent, KeyFocus, KeyHandler, KeyUpdate,
    Mods, OnKey, PathPart, PhantomData, Press, Tx, Value, View, json,
};
use inuit::{Frame, Host, Input};
use inuit_core::{edit::Move, math::Rect};
use std::{fmt::Write, fs, rc::Rc};

/// The most working memory a view asks Inuit's host for. It is the scratch
/// memory of one frame's layout, not all the memory a program uses.
const MAX_LAYOUT_ROOM: usize = 64 * 1024 * 1024;

// The chord names the US position. Live Control presses also carry the XKB symbol.
#[cfg(target_os = "linux")]
fn linux_shortcut(mut name: &str, symbol: Option<char>) -> Option<KeyEvent> {
    let mut mods = Mods::NONE;
    while let Some((prefix, rest)) = name.split_once('+') {
        match prefix {
            "ctrl" => mods.ctrl = true,
            "alt" => mods.alt = true,
            "shift" => mods.shift = true,
            "cmd" => mods.logo = true, // Inuit calls Super cmd, Rune calls Ctrl primary.
            _ => return None,
        }
        name = rest;
    }
    mods.cmd = mods.ctrl;
    let key = match name {
        "enter" => Key::Enter,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "escape" => Key::Escape,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "home" => Key::Home,
        "end" => Key::End,
        "tab" => Key::Tab,
        "space" => Key::Text(" ".into()),
        _ if name.len() == 1 => {
            let mut c = name.as_bytes()[0] as char;
            if let Some(logical) = symbol {
                // Non-ASCII commands use the unshifted US position, even with Shift.
                if logical.is_ascii_graphic() {
                    c = logical;
                }
            } else if mods.shift {
                c = match "`1234567890-=[]\\;',./".find(c) {
                    Some(i) => b"~!@#$%^&*()_+{}|:\"<>?"[i] as char,
                    None => c.to_ascii_uppercase(),
                };
            }
            if mods.cmd {
                Key::Command(c.to_ascii_lowercase())
            } else {
                Key::Text(c.to_string())
            }
        }
        _ => return None,
    };
    Some(KeyEvent { key, mods })
}

enum Pending {
    /// A pointer hit. Its index belongs to the current view, or to the focus
    /// order of the view that received the hit when that is another view.
    Focus(Option<usize>, Option<Rc<FocusOrder>>),
    Press(usize),
    Key(KeyEvent, Tx),
}

/// The viewport and environment a view is laid out with. The view that was
/// drawn last keeps the ones it was drawn with, so that a resize or a scale
/// change moves nothing the user still sees.
#[derive(Clone, Copy)]
struct Placement {
    viewport: (f32, f32),
    env: Env,
}

#[derive(Clone)]
struct HitView {
    ir: Rc<Vec<u8>>,
    order: Rc<FocusOrder>,
    placement: Placement,
}

// A pointer hit queued before a rebuild may no longer have a live key route.
// Its path still names the focus until navigation, blur or the next rebuild.
enum Focused {
    Live(usize),
    Detached {
        old: Rc<FocusOrder>,
        index: usize,
        elapsed: f64,
    },
}

impl Focused {
    fn source<'a>(&'a self, current: &'a FocusOrder) -> (&'a FocusOrder, usize) {
        match self {
            Self::Live(i) => (current, *i),
            Self::Detached { old, index, .. } => (old, *index),
        }
    }
}

struct HeldActivation {
    key: Key,
    target: Option<(PathPart, Option<u32>)>,
    parents: Vec<PathPart>,
}

impl HeldActivation {
    fn matches_focus(&self, focused: Option<(&FocusOrder, usize)>) -> bool {
        match (&self.target, focused) {
            (None, None) => true,
            (Some((id, position)), Some((order, i))) => {
                let target = &order.targets[i];
                target.id == *id
                    && target.repeated_key.then_some(target.position) == *position
                    && order.parents(i).map(|s| &s.id).eq(&self.parents)
            }
            _ => false,
        }
    }
}

impl FocusOrder {
    fn is_named(&self, index: usize, key: &str) -> bool {
        !self.has_unnamed
            || !key.starts_with('#')
            || self.named.as_ref().is_some_and(|names| names[index])
    }

    fn path(&self, i: usize) -> impl Iterator<Item = &PathPart> {
        self.parents(i)
            .rev()
            .map(|s| &s.id)
            .chain([&self.targets[i].id])
    }

    // Slots include disabled and passive nodes, in preorder. A surviving path
    // can still hand focus on even when it no longer has a keyboard route.
    fn contains_path(&self, old: &Self, i: usize) -> bool {
        let mut slots = self.slots.iter().flatten();
        let mut parent = 0;
        for part in old.path(i) {
            let Some(&(at, ..)) = slots.find(|(_, p, id)| *p == parent && id == part) else {
                return false;
            };
            parent = at;
        }
        true
    }

    // Tab can arrive before the next rebuild settles a detached pointer focus.
    // Start at the control's current place if it still exists, or at the edge.
    fn tab_gap(&self, old: &Self, i: usize, frame: &Frame<'_>) -> usize {
        let nodes = frame.screen.nodes;
        let mut at = inuit_core::tree::ROOT;
        let mut positions = Vec::new();
        for part in old.path(i) {
            let parent = &nodes[at as usize];
            let mut matches = parent.children().filter(|&j| {
                let key = nodes[j as usize].key;
                let named = self.is_named(j as usize, key);
                match part {
                    PathPart::Key(k) => named && key == k.as_ref(),
                    PathPart::Position(p) => !named && (j - parent.first_child) as usize == *p,
                }
            });
            let Some(child) = matches.next() else {
                return 0;
            };
            // An unkeyed hit cannot anchor Tab in one of two identical branches.
            if matches!(old.targets[i].id, PathPart::Position(_))
                && matches!(part, PathPart::Key(_))
                && matches.next().is_some()
            {
                return 0;
            }
            positions.push(child - parent.first_child);
            at = child;
        }
        (0..self.targets.len())
            .find(|&j| {
                self.positions(j)
                    .rev()
                    .cmp(positions.iter().copied())
                    .is_ge()
            })
            .unwrap_or(self.targets.len())
    }

    // Follow the explicit view keys and Inuit's laid-out child ranges together.
    // Screen storage groups siblings and can include generated keys and labels.
    fn measure(
        &mut self,
        root: &Value,
        frame: &Frame<'_>,
        request: Option<&FocusRequest>,
    ) -> Option<(usize, bool)> {
        let scope = request.and_then(|r| r.scope.as_deref());
        let mut wanted = request.filter(|_| scope != Some(""));
        let first = frame.screen.nodes[0].children().next()?;
        let mut stack = vec![(root, first, scope.is_none(), None)];
        if let Some(names) = &mut self.named {
            names.resize(frame.screen.nodes.len(), false);
        }
        let mut found = None;
        let mut target = 0;
        let mut preorder = 0;
        while let Some((node, index, in_scope, mut ring)) = stack.pop() {
            preorder += 1;
            let key = node["style"]["id"].as_str();
            if let Some(names) = &mut self.named {
                names[index as usize] = key.is_some();
            }
            let rect = frame.layout.nodes[index as usize].rect;
            let shown = rect.w > 0. && rect.h > 0.;
            if in_scope
                && shown
                && let Some(r) = wanted
                && key == Some(&r.key)
            {
                // Only the first shown match counts, even if it has no targets.
                ring = Some(r.ring);
                wanted = None;
            }
            if self
                .targets
                .get(target)
                .is_some_and(|t| t.preorder == preorder)
            {
                self.targets[target].collapsed = !shown;
                if shown && let Some(ring) = ring {
                    found.get_or_insert((target, ring));
                }
                target += 1;
                if target == self.targets.len() && self.named.is_none() {
                    break;
                }
            }
            if let Some(children) = node["children"].as_array() {
                let inside = in_scope || key == scope;
                let indices = frame.screen.nodes[index as usize].children();
                for (child, i) in children.iter().zip(indices).rev() {
                    stack.push((child, i, inside, ring));
                }
            }
        }
        // A collapsed member splits a run just like a nested group does.
        if !self.runs.is_empty() && self.targets.iter().any(|t| t.collapsed) {
            let mut heads = vec![None; self.runs.len()];
            for run in std::mem::take(&mut self.runs) {
                for i in run.start..run.end {
                    if !self.targets[i].collapsed {
                        self.group_target(&mut heads[run.first], i);
                    }
                }
            }
            self.group_entries.retain(|_, first| {
                let Some(visible) = heads[*first] else {
                    return false;
                };
                *first = visible;
                true
            });
        }
        found
    }
}

pub struct Runtime<S> {
    pub state: S,
    pub on_key: Option<OnKey<S>>,
    view: View<S>,
    cx: Cx<S>,
    viewport: (f32, f32),
    host: Host,
    ir: Rc<Vec<u8>>,
    dirty: bool,
    handlers: Vec<Press>,
    order: FocusOrder,
    keys: Vec<KeyHandler>,
    preview_path: Vec<usize>,
    focused: Option<Focused>,
    key_focus: Option<Box<KeyFocus>>,
    focus_visible: bool,
    activation: Option<Box<HeldActivation>>,
    centers: Vec<(String, (f32, f32))>,
    down: Option<(usize, f32, f32)>,
    shift: bool,
    #[cfg(target_os = "linux")]
    commands: Vec<(usize, char)>,
    queued: Vec<Pending>,
    /// Why the view being rebuilt could not be laid out for a focus
    /// measurement. The frame reports it and draws nothing.
    unmeasured: Option<String>,
    /// The view that was drawn last. It is kept while a newer view has not
    /// been drawn, so that a press hits what the user sees and nothing unseen.
    /// Only one is kept, however many rebuilds or failed frames follow.
    shown: Option<HitView>,
    /// The viewport and environment the current view was drawn with. It is
    /// None while the current view has not been drawn since it was built.
    drawn: Option<Placement>,
    /// Whether the current view has not been drawn, also when the frame rebuilt
    /// it on arrival. A press then hits the view that was drawn last.
    stale: bool,
    /// Whether the last frame could not be drawn. While no view has been
    /// drawn, a press then hits nothing until a view is drawn.
    refused: bool,
}

/// Lays out the view once in the host's working memory.
fn layout<'a>(
    host: &'a mut Host,
    ir: &'a [u8],
    viewport: (f32, f32),
    env: Env,
) -> Result<Frame<'a>, inuit::FrameError> {
    let context: &[u8] = if env.system_dark {
        br#"{"inuit":{"appearance":"dark"}}"#
    } else {
        br#"{"inuit":{"appearance":"light"}}"#
    };
    host.frame(ir, context, viewport.0, viewport.1, env.scale)
}

/// The bytes a frame needed when the host's working memory was too small.
/// Reading a view reports a full arena as a read error, as Inuit's C interface
/// reads it; laying the view out reports a full frame.
fn needed_room(error: &inuit::FrameError) -> Option<usize> {
    use inuit_core::{json::JsonError, tree::ReadError};
    match error {
        inuit::FrameError::Full(full) => Some(full.needed),
        inuit::FrameError::Read(
            ReadError::Scratch(full) | ReadError::Json(JsonError::Full(full)),
        ) => Some(full.needed),
        _ => None,
    }
}

/// Lays out the view in the host's working memory and gives the frame to
/// `use_frame`. When the working memory is too small, the host takes more, up
/// to [`MAX_LAYOUT_ROOM`], and the view is laid out again. A frame runs no
/// handler, so no callback repeats. A view that needs more than that fails
/// with Inuit's "the arena is full" error.
fn with_frame<R>(
    host: &mut Host,
    ir: &[u8],
    viewport: (f32, f32),
    env: Env,
    use_frame: impl FnOnce(Frame<'_>) -> R,
) -> Result<R, String> {
    loop {
        match layout(host, ir, viewport, env) {
            Ok(frame) => return Ok(use_frame(frame)),
            Err(error) => {
                let needed = needed_room(&error);
                if needed.is_none_or(|needed| !host.grow_room_for(needed, MAX_LAYOUT_ROOM)) {
                    return Err(error.to_string());
                }
            }
        }
    }
}

/// Whether a point lies in a control with the given press handler, in a view
/// laid out as `placement` says. A view that cannot be laid out holds no such
/// control.
fn contains_press(
    host: &mut Host,
    ir: &[u8],
    placement: Placement,
    index: usize,
    x: f32,
    y: f32,
) -> bool {
    with_frame(host, ir, placement.viewport, placement.env, |frame| {
        let scale = frame.screen.scale;
        frame
            .screen
            .nodes
            .iter()
            .zip(frame.layout.nodes)
            .any(|(node, laid)| {
                laid.contains(x * scale, y * scale) && node.event.parse() == Ok(index)
            })
    })
    .unwrap_or(false)
}

/// Keeps the center of each node that names a complete Rune path, for
/// `Runtime::find`.
fn remember(frame: &Frame<'_>, order: &FocusOrder, centers: &mut Vec<(String, (f32, f32))>) {
    let scale = frame.screen.scale;
    for (i, node) in frame.screen.nodes.iter().enumerate() {
        // Only the view root's implicit #0 is a complete Rune path.
        if i > 1 && !order.is_named(i, node.key) {
            continue;
        }
        let r = frame.layout.nodes[i].rect;
        centers.push((
            node.key.to_owned(),
            ((r.x + r.w / 2.) / scale, (r.y + r.h / 2.) / scale),
        ));
    }
}

impl<S: 'static> Runtime<S> {
    pub fn new(state: S, view: View<S>, viewport: (f32, f32), env: Env) -> Self {
        let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
        Self {
            state,
            on_key: None,
            view,
            viewport,
            cx: Cx {
                env,
                state: PhantomData,
            },
            host: Host::from_font(font, 0).expect("cannot load Geist"),
            ir: Rc::new(vec![]),
            dirty: true,
            handlers: vec![],
            order: FocusOrder::default(),
            keys: vec![],
            preview_path: vec![],
            focused: None,
            key_focus: None,
            focus_visible: false,
            activation: None,
            centers: vec![],
            down: None,
            shift: false,
            #[cfg(target_os = "linux")]
            commands: vec![],
            queued: vec![],
            unmeasured: None,
            shown: None,
            drawn: None,
            stale: false,
            refused: false,
        }
    }

    pub fn env(&self) -> Env {
        self.cx.env
    }

    pub fn set_system_dark(&mut self, dark: bool) {
        if self.cx.env.system_dark != dark {
            self.cx.env.system_dark = dark;
            self.dirty = true;
        }
    }

    pub fn find(&self, key: &str) -> Option<(f32, f32)> {
        self.centers
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, xy)| *xy)
    }

    fn draw(&mut self) -> Result<Frame<'_>, String> {
        let placement = Placement {
            viewport: self.viewport,
            env: self.cx.env,
        };
        let frame = layout(&mut self.host, &self.ir, placement.viewport, placement.env)
            .map_err(|error| error.to_string())?;
        if self.centers.is_empty() {
            remember(&frame, &self.order, &mut self.centers);
        }
        self.drawn = Some(placement);
        self.shown = None;
        self.stale = false;
        self.refused = false;
        Ok(frame)
    }

    fn target(&mut self, x: f32, y: f32, displayed: Option<&HitView>) -> Option<usize> {
        // A frame could not be drawn and no view has been drawn yet. A press
        // hits nothing until a view is drawn.
        if self.refused && self.drawn.is_none() && self.shown.is_none() {
            return None;
        }
        // While a newer view has not been drawn, a press hits the view that was
        // drawn last, and nothing while the newer view cannot be drawn.
        let stale = self.stale && self.shown.is_some() && displayed.is_none();
        if stale && !self.drawable() {
            return None;
        }
        let shown = if stale { self.shown.as_ref() } else { None };
        let hit = displayed.or(shown);
        // A kept view is laid out as it was drawn, so that a resize or a scale
        // change moves nothing the user still sees.
        let (ir, order, placement) = match hit {
            Some(view) => (&view.ir, view.order.as_ref(), view.placement),
            None => (
                &self.ir,
                &self.order,
                Placement {
                    viewport: self.viewport,
                    env: self.cx.env,
                },
            ),
        };
        // The hit names the view that received it, so that the control it
        // names is found in the current view when the hit is dispatched.
        let hit_order = hit.map(|view| Rc::clone(&view.order));
        if ir.is_empty() {
            return None;
        }
        // A view that cannot be laid out has nothing to press.
        let Placement { viewport, env } = placement;
        let index = with_frame(&mut self.host, ir, viewport, env, |frame| {
            let scale = frame.screen.scale;
            let hit = frame.hit(x * scale, y * scale);
            let press = hit.and_then(|hit| frame.screen.pressable(hit));
            if !order.targets.is_empty() || self.focused.is_some() {
                let mut target = None;
                let mut at = hit;
                let mut reached_press = false;
                while let Some(index) = at {
                    let node = &frame.screen.nodes[index as usize];
                    reached_press |= press == at;
                    // Inuit supplies its own keys for unkeyed nodes. Match the exact
                    // sibling positions from this view, not a synthesized key.
                    target = order.targets.iter().enumerate().position(|(i, t)| {
                        if let PathPart::Key(key) = &t.id
                            && key.as_ref() != node.key
                        {
                            return false;
                        }
                        let mut child = index;
                        for position in order.positions(i) {
                            let parent = frame.screen.nodes[child as usize].parent;
                            if child != frame.screen.nodes[parent as usize].first_child + position {
                                return false;
                            }
                            child = parent;
                        }
                        child == inuit_core::tree::ROOT
                    });
                    if target.is_some() || index == inuit_core::tree::ROOT {
                        break;
                    }
                    at = Some(node.parent);
                }
                if target.is_some() || self.focused.is_some() {
                    self.queued.push(Pending::Focus(target, hit_order));
                }
                // A focusable child blocks a press above it, but not one inside it.
                if target.is_some() && !reached_press {
                    return None;
                }
            }
            frame.screen.node(press?)?.event.parse().ok()
        })
        .unwrap_or(None)?;
        match hit {
            Some(_) => self.order.captured_press(order, index),
            None => Some(index),
        }
    }

    /// Whether the current view can be laid out.
    fn drawable(&mut self) -> bool {
        with_frame(&mut self.host, &self.ir, self.viewport, self.cx.env, |_| ()).is_ok()
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.pointer_down_in(x, y, None);
    }

    fn pointer_down_in(&mut self, x: f32, y: f32, displayed: Option<&HitView>) {
        // The pointer changes mode immediately, even for keys waiting in the queue.
        self.focus_visible = false;
        self.down = self.target(x, y, displayed).map(|index| (index, x, y));
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        let Some((index, px, py)) = self.down.take() else {
            return;
        };
        // A stationary release belongs to the captured button, even after a key event.
        if (x, y) != (px, py) {
            if !Rect::new(0., 0., self.viewport.0, self.viewport.1).contains(x, y) {
                return;
            }
            // A release is delivered only when the view in front of the program
            // can be drawn.
            if self.shown.is_some() && !self.drawable() {
                return;
            }
            // Track the captured button's bounds where the user sees them: in the
            // view drawn last while a newer one has not been drawn, and otherwise
            // in the current view. A view that cannot be laid out cannot confirm
            // the captured control, so the press is dropped rather than given to
            // another.
            let inside = match self.shown.as_ref() {
                Some(view) => match view.order.captured_press(&self.order, index) {
                    Some(index) => {
                        contains_press(&mut self.host, &view.ir, view.placement, index, x, y)
                    }
                    None => false,
                },
                None => contains_press(
                    &mut self.host,
                    &self.ir,
                    Placement {
                        viewport: self.viewport,
                        env: self.cx.env,
                    },
                    index,
                    x,
                    y,
                ),
            };
            if !inside {
                return;
            }
        } else if self.drawn.is_none() {
            // The view changed since it was drawn. A release acts on it only
            // when it can be drawn, so nothing unseen is activated.
            if !self.drawable() {
                return;
            }
        }
        self.queued.push(Pending::Press(index));
    }

    pub fn key(&mut self, event: KeyEvent) {
        self.queued.push(Pending::Key(event, Tx::default()));
    }

    pub fn repeat_key(&mut self, event: KeyEvent) {
        self.queued.push(Pending::Key(
            event,
            Tx {
                key_repeat: true,
                ..Tx::default()
            },
        ));
    }

    pub fn frame(&mut self, dt: f64) -> bool {
        let dirty = self.update();
        // Rune steps exits after dispatch, including on otherwise idle frames.
        if let Some(Focused::Detached { elapsed, .. }) = &mut self.focused {
            *elapsed += dt.max(0.);
        }
        if dirty {
            self.drawn(|_| ()).expect("cannot lay out Rune view");
        }
        dirty
    }

    /// Lays out the view as [`Self::draw`] does and gives the frame to
    /// `use_frame`, in a host that takes more working memory when the view
    /// does not fit. A view is drawn once, however many attempts it takes.
    fn drawn<R>(&mut self, use_frame: impl FnOnce(Frame<'_>) -> R) -> Result<R, String> {
        if let Some(error) = self.unmeasured.take() {
            return Err(error);
        }
        let Self {
            host,
            ir,
            order,
            centers,
            viewport,
            cx,
            ..
        } = self;
        let placement = Placement {
            viewport: *viewport,
            env: cx.env,
        };
        let drawn = with_frame(host, ir, placement.viewport, placement.env, |frame| {
            if centers.is_empty() {
                remember(&frame, order, centers);
            }
            use_frame(frame)
        });
        if drawn.is_ok() {
            // This view is the one a press hits from now on.
            self.drawn = Some(placement);
            self.shown = None;
            self.stale = false;
            self.refused = false;
        }
        drawn
    }

    fn update(&mut self) -> bool {
        let rebuilt = self.dispatch(None);
        let dirty = self.take_dirty();
        if dirty {
            self.rebuild(false);
        }
        dirty || rebuilt || self.unmeasured.is_some()
    }

    fn dispatch(&mut self, mut hit_view: Option<Rc<FocusOrder>>) -> bool {
        let tab_target = |order: &FocusOrder, from: Option<usize>, gap: usize, back: bool| {
            let runs = &order.runs;
            let run_at = |i| order.run_at(i);
            let n = order.targets.len();
            let current = from.and_then(run_at);
            let advance = |start: usize, end: usize| {
                if back {
                    if start == 0 { n - 1 } else { start - 1 }
                } else if end == n {
                    0
                } else {
                    end
                }
            };
            let mut i = match (from, current) {
                (_, Some(run)) => advance(run.start, run.end),
                (Some(i), None) => advance(i, i + 1),
                (None, None) => advance(gap, gap),
            };
            let start = i;
            loop {
                if order.targets[i].collapsed {
                    i = advance(i, i + 1);
                    if i == start {
                        return from;
                    }
                    continue;
                }
                let Some(run) = run_at(i) else {
                    return Some(i);
                };
                // Only the focused run represents its group. All other groups
                // enter at their first run, even when moving backwards.
                if let Some(active) = current
                    && active.start == run.start
                {
                    return from;
                }
                if runs[run.first].start == run.start
                    && current.is_none_or(|r| r.first != run.first)
                {
                    return Some(run.start);
                }
                i = advance(run.start, run.end);
            }
        };
        // All queued pointer indices refer to the view that received the hits.
        // Keys see pending changes, so retain that first view's paths, not its callbacks.
        let mut queue = std::mem::take(&mut self.queued);
        // Whether a hit that named another view was dispatched.
        let mut named = false;
        let last_hit = queue
            .iter()
            .rposition(|e| matches!(e, Pending::Focus(Some(_), _)))
            .unwrap_or(0);
        for (index, event) in queue.drain(..).enumerate() {
            match event {
                Pending::Focus(None, _) => self.dirty |= self.focused.take().is_some(),
                Pending::Focus(Some(i), view) => {
                    named |= view.is_some();
                    self.focus_visible = false;
                    // The hit is resolved in the current view by the control it names.
                    self.focused = Some(match view.as_ref().or(hit_view.as_ref()) {
                        None => Focused::Live(i),
                        Some(old) => self
                            .order
                            .find_target(old, i)
                            .filter(|&j| !self.order.targets[j].collapsed)
                            .map(Focused::Live)
                            .unwrap_or_else(|| Focused::Detached {
                                old: Rc::clone(old),
                                index: i,
                                elapsed: 0.,
                            }),
                    });
                }
                Pending::Press(index) => {
                    let index = match &hit_view {
                        Some(old) => match self.order.captured_press(old, index) {
                            Some(i) => i,
                            None => continue,
                        },
                        None => index,
                    };
                    self.handlers[index](&mut self.state);
                    self.dirty = true;
                }
                Pending::Key(event, mut tx) => {
                    if self.take_dirty() {
                        let previous = self.rebuild(index < last_hit);
                        hit_view.get_or_insert(previous);
                    }
                    let focused = self.focused.as_ref().map(|f| f.source(&self.order));
                    if tx.key_repeat() {
                        if let Some(held) = &self.activation
                            && held.key == event.key
                            && !held.matches_focus(focused)
                        {
                            continue;
                        }
                    } else {
                        self.activation = (matches!(event.key, Key::Enter | Key::Escape)
                            || matches!(&event.key, Key::Text(t) if t == " "))
                        .then(|| {
                            Box::new(HeldActivation {
                                key: event.key.clone(),
                                target: focused.map(|(order, i)| {
                                    let t = &order.targets[i];
                                    (t.id.clone(), t.repeated_key.then_some(t.position))
                                }),
                                parents: focused
                                    .into_iter()
                                    .flat_map(|(order, i)| order.parents(i))
                                    .map(|s| s.id.clone())
                                    .collect(),
                            })
                        });
                    }
                    tx.focus = self.key_focus.take();
                    tx.focus_visible = self.focus_visible;
                    if let Some((order, i)) = focused {
                        let focus = tx.focus.get_or_insert_default();
                        match &order.targets[i].id {
                            PathPart::Key(key) => focus.current.push_str(key),
                            PathPart::Position(p) => write!(focus.current, "#{p}").unwrap(),
                        }
                    }
                    let plain = matches!(event.mods, Mods::NONE | Mods::SHIFT);
                    let tab = event.key == Key::Tab && plain && !self.order.targets.is_empty();
                    let space =
                        event.mods == Mods::NONE && matches!(&event.key, Key::Text(t) if t == " ");
                    self.focus_visible |= plain
                        && matches!(
                            event.key,
                            Key::Tab
                                | Key::Left
                                | Key::Right
                                | Key::Up
                                | Key::Down
                                | Key::Home
                                | Key::End
                        );
                    let mut handled = false;
                    if let Some(Focused::Live(i)) = self.focused {
                        let target = self.order.targets[i].handler;
                        let route = std::iter::successors(Some(target), |&j| self.keys[j].parent);
                        self.preview_path.clear();
                        if self.order.has_preview {
                            self.preview_path.extend(route.clone());
                        }
                        let previews = self
                            .preview_path
                            .iter()
                            .rev()
                            .map(|&j| (j, &self.keys[j].preview));
                        let bubbles = route.map(|j| (j, &self.keys[j].handle));
                        handled = previews.chain(bubbles).any(|(index, handler)| {
                            tx.key_on_focused = index == target;
                            handler
                                .as_ref()
                                .is_some_and(|handle| handle(&mut self.state, &event, &mut tx))
                        });
                        tx.key_on_focused = false;
                        if handled {
                            self.dirty |= tx.update != KeyUpdate::Live;
                        } else if space {
                            if !tx.key_repeat()
                                && let Some(press) = self.keys[target].press
                            {
                                self.handlers[press](&mut self.state);
                                self.dirty = true;
                            }
                            handled = true;
                        } else if event.mods == Mods::NONE
                            && let Some(run) = self.order.run_at(i).or_else(|| {
                                let first = self.order.group_entries.get(&i)?;
                                Some(&self.order.runs[*first])
                            })
                        {
                            let runs = &self.order.runs;
                            let first = &runs[run.first];
                            // A container precedes its members. If it is itself a member
                            // of an outer group, that group's run takes precedence.
                            let dest = match (&event.key, i < run.start) {
                                (Key::Home, _) | (Key::Right | Key::Down, true) => {
                                    Some(first.start)
                                }
                                (Key::End, _) | (Key::Left | Key::Up, true) => {
                                    Some(runs[first.prev].end - 1)
                                }
                                (Key::Left | Key::Up, false) => Some(if i == run.start {
                                    runs[run.prev].end - 1
                                } else {
                                    i - 1
                                }),
                                (Key::Right | Key::Down, false) => Some(if i + 1 == run.end {
                                    runs[run.next].start
                                } else {
                                    i + 1
                                }),
                                _ => None,
                            };
                            if let Some(j) = dest {
                                self.focused = Some(Focused::Live(j));
                                handled = true;
                            }
                        }
                    }
                    if !handled
                        && tab
                        && let Some(focus) = &self.focused
                    {
                        let (from, gap) = match focus {
                            Focused::Live(i) => (Some(*i), 0),
                            // A view that cannot be laid out has no gap to measure.
                            Focused::Detached { old, index, .. } => (
                                None,
                                with_frame(
                                    &mut self.host,
                                    &self.ir,
                                    self.viewport,
                                    self.cx.env,
                                    |frame| self.order.tab_gap(old, *index, &frame),
                                )
                                .unwrap_or(0),
                            ),
                        };
                        if let Some(j) = tab_target(&self.order, from, gap, event.mods.shift) {
                            self.focused = Some(Focused::Live(j));
                            handled = true;
                        }
                    }
                    if !handled {
                        if self
                            .on_key
                            .is_some_and(|handle| handle(&mut self.state, &event, &mut tx))
                        {
                            self.dirty |= tx.update != KeyUpdate::Live;
                        } else if tab && self.focused.is_none() {
                            self.focused = tab_target(&self.order, None, 0, event.mods.shift)
                                .map(Focused::Live);
                        }
                    }
                    self.key_focus = tx.focus;
                }
            }
        }
        self.queued = queue;
        named || hit_view.is_some()
    }

    fn take_dirty(&mut self) -> bool {
        // Resolve the previous key's requests only at a routing boundary, after
        // intervening pointer actions. A focus request supersedes a blur.
        if let Some(f) = &mut self.key_focus {
            f.current.clear();
            if std::mem::take(&mut f.blur) && f.request.is_none() {
                self.dirty |= self.focused.take().is_some();
            }
            self.dirty |= f.request.is_some();
        }
        std::mem::take(&mut self.dirty)
    }

    fn rebuild(&mut self, pending_hit: bool) -> Rc<FocusOrder> {
        let focus_to = self.key_focus.as_mut().and_then(|f| f.request.take());
        self.centers.clear();
        self.handlers.clear();
        let previous = Rc::new(std::mem::take(&mut self.order));
        // Keep the view that was drawn last while a newer one has not been drawn,
        // with the viewport and environment it was drawn with. It is shared with
        // the frame that keeps it for a later press, and stays until a newer view
        // is drawn.
        if let Some(placement) = self.drawn.take() {
            self.shown = Some(HitView {
                ir: Rc::clone(&self.ir),
                order: Rc::clone(&previous),
                placement,
            });
        }
        self.keys.clear();
        let mut view = (self.view)(&self.state, &mut self.cx);
        let mut counts = Default::default();
        view.resolve_focus_keys(&mut Default::default(), &mut counts);
        // A queued hit can name a disabled path even if the entire view is passive.
        if counts.targets != 0 || pending_hit {
            self.order.targets.reserve_exact(counts.targets);
            self.order.scopes.reserve_exact(counts.scopes);
            self.order.slots = Some(Vec::with_capacity(counts.slots));
        }
        let root = view.lower(
            &mut self.handlers,
            &mut self.order,
            &mut self.keys,
            None,
            None,
            (0, 0),
        );
        self.down = self
            .down
            .and_then(|(i, x, y)| Some((self.order.captured_press(&previous, i)?, x, y)));
        self.ir = Rc::new(json!({"version":7, "root":[root]}).to_string().into_bytes());
        let measured = if (self.order.has_unnamed && self.order.named.is_some())
            || self.order.measure_targets
            || (focus_to.is_some() && !self.order.targets.is_empty())
        {
            with_frame(
                &mut self.host,
                &self.ir,
                self.viewport,
                self.cx.env,
                |frame| self.order.measure(&root, &frame, focus_to.as_ref()),
            )
            // The frame reports why the view could not be measured and draws nothing.
            .unwrap_or_else(|error| {
                self.unmeasured = Some(error);
                // Measure again on the next frame, so that a control which
                // collapsed or moved is not kept in focus.
                self.dirty = true;
                None
            })
        } else {
            None
        };
        if let Some((target, ring)) = measured {
            self.focused = Some(Focused::Live(target));
            self.focus_visible = ring;
        } else {
            self.focused = self.focused.as_ref().and_then(|f| {
                let (source, i) = f.source(&previous);
                if let Focused::Detached { elapsed, .. } = f {
                    // Rune's default SETTLE_EXIT spring starts at full opacity.
                    // Below one alpha step the old node no longer anchors rescue.
                    let x = (std::f32::consts::TAU / 0.24) * *elapsed as f32;
                    if (1. + x) * (-x).exp() < 1. / 255.
                        && !previous.contains_path(source, i)
                        && !self.order.contains_path(source, i)
                    {
                        return None;
                    }
                }
                self.order.restore(source, i).map(Focused::Live)
            });
        }
        previous
    }

    pub fn click(&mut self, key: &str) {
        self.frame(0.0);
        let (x, y) = self
            .find(key)
            .unwrap_or_else(|| panic!("no Rune element named {key}"));
        self.pointer_down(x, y);
        self.pointer_up(x, y);
        self.frame(0.0);
    }
}

#[cfg(target_os = "linux")]
impl<S: 'static> inuit_window::LinuxFrames for Runtime<S> {
    fn linux_press(&mut self, _: usize, _: u32, _: u32, _: bool, _: bool, _: bool) {}

    fn linux_command(&mut self, index: usize, symbol: Option<char>) -> bool {
        if let Some(c) = symbol {
            self.commands.push((index, c));
        }
        symbol.is_none()
    }
}

impl<S: 'static> inuit_window::Frames for Runtime<S> {
    #[cfg(target_os = "macos")]
    fn handles_escape(&self) -> bool {
        self.on_key.is_some()
            || self
                .keys
                .iter()
                .any(|key| key.preview.is_some() || key.handle.is_some())
    }

    fn frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        self.frame_with_repeats(width, height, scale, input, &[], draw)
    }

    fn frame_with_repeats(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        repeats: &[usize],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        if self.viewport != (width, height) || self.cx.env.scale != scale {
            self.viewport = (width, height);
            self.cx.env.scale = scale;
            self.down = None;
            self.dirty = true;
        }
        self.update();
        self.stale = self.drawn.is_none() && self.shown.is_some();
        // A tap is a press and a release, so it counts as the last press.
        let last_down = input
            .iter()
            .rposition(|e| matches!(e, Input::PressDown(..) | Input::Tap(..)))
            .unwrap_or(0);
        let mut displayed: Option<HitView> = None;
        for (index, event) in input.iter().enumerate() {
            let tx = || Tx {
                key_repeat: repeats.binary_search(&index).is_ok(),
                ..Tx::default()
            };
            let mut key = |key, shift| {
                let mods = if shift { Mods::SHIFT } else { Mods::NONE };
                self.queued.push(Pending::Key(KeyEvent { key, mods }, tx()));
            };
            match *event {
                Input::Text(ref text)
                    if (self.on_key.is_some() || self.focused.is_some()) && !text.is_empty() =>
                {
                    key(Key::Text(text.clone()), self.shift)
                }
                #[cfg(target_os = "linux")]
                Input::Key(inuit::Key::Command(ref chord))
                    if self.on_key.is_some() || self.focused.is_some() =>
                {
                    let symbol = self
                        .commands
                        .binary_search_by_key(&index, |entry| entry.0)
                        .ok()
                        .map(|i| self.commands[i].1);
                    let Some(event) = linux_shortcut(&chord.name, symbol) else {
                        continue;
                    };
                    self.queued.push(Pending::Key(event, tx()));
                }
                Input::Key(inuit::Key::Modifier {
                    modifier: "shift",
                    pressed,
                }) => {
                    self.shift = pressed;
                    continue;
                }
                Input::Key(inuit::Key::Move { to, extend }) => {
                    let direction = match to {
                        Move::Backward => Key::Left,
                        Move::Forward => Key::Right,
                        Move::Start => Key::Home,
                        Move::End => Key::End,
                    };
                    key(direction, extend)
                }
                Input::Key(inuit::Key::Tab) => key(Key::Tab, false),
                Input::Key(inuit::Key::BackTab) => key(Key::Tab, true),
                Input::Key(inuit::Key::Up) => key(Key::Up, self.shift),
                Input::Key(inuit::Key::Down) => key(Key::Down, self.shift),
                Input::Key(inuit::Key::Enter) => key(Key::Enter, self.shift),
                Input::Key(inuit::Key::Backspace) => key(Key::Backspace, self.shift),
                Input::Key(inuit::Key::Delete) => key(Key::Delete, self.shift),
                Input::Key(inuit::Key::Escape) => key(Key::Escape, self.shift),
                Input::PressDown(x, y) | Input::Tap(x, y) => {
                    self.pointer_down_in(x / scale, y / scale, displayed.as_ref());
                    // A tap is released at once, where it was pressed.
                    if matches!(event, Input::Tap(..)) {
                        self.pointer_up(x / scale, y / scale);
                    }
                    // Each hit names the view that received it. The view kept
                    // for this batch is released after the last press.
                    if index == last_down {
                        displayed = None;
                    }
                }
                Input::PressUp(x, y) => self.pointer_up(x / scale, y / scale),
                _ => continue,
            }
            self.dispatch(None);
            if self.take_dirty() {
                // A later down still hits what the user saw. Keep paths and geometry,
                // never callbacks, while keys and releases commit in input order.
                if index < last_down && displayed.is_none() && !self.stale {
                    let current = self.drawn.is_none().then(|| Rc::clone(&self.ir));
                    let order = self.rebuild(true);
                    displayed = match current {
                        Some(ir) => Some(HitView {
                            ir,
                            order,
                            placement: Placement {
                                viewport: self.viewport,
                                env: self.cx.env,
                            },
                        }),
                        // The rebuild kept the view that was drawn last.
                        None => self.shown.clone(),
                    };
                } else {
                    self.rebuild(false);
                }
            }
        }
        #[cfg(target_os = "linux")]
        self.commands.clear();
        let drawn = self.drawn(|frame| {
            draw(inuit_gpu::Source {
                records: frame.records,
                masks: &frame.pages,
                pictures: &frame.images,
                marks: &frame.marks,
            })
        });
        if drawn.is_err() {
            // From now on a press hits the view that was drawn last, and
            // nothing until a view is drawn when there is none. A press begun
            // in this frame is then dropped, so that its release cannot reach
            // a control nobody has seen. A press on a drawn view is kept.
            if self.drawn.is_none() && self.shown.is_none() {
                self.down = None;
            }
            self.stale = self.shown.is_some();
            self.refused = true;
        }
        drawn
    }
}

fn script_mods(step: &Value) -> Mods {
    let mut mods = Mods::NONE;
    for (option, value) in step.as_object().unwrap() {
        let flag = match option.as_str() {
            "t" | "type" | "name" | "repeat" => continue,
            "cmd" => &mut mods.cmd,
            "ctrl" => &mut mods.ctrl,
            "alt" => &mut mods.alt,
            "logo" => &mut mods.logo,
            "shift" => &mut mods.shift,
            _ => panic!("unsupported key option: {option}"),
        };
        *flag = value.as_bool().expect("expected boolean modifier");
    }
    // Script ctrl is physical only. Only cmd implies a second flag.
    if mods.cmd {
        if cfg!(any(target_os = "macos", target_os = "ios")) {
            mods.logo = true;
        } else {
            mods.ctrl = true;
        }
    }
    mods
}

pub fn run<S: 'static>(spec: AppSpec<S>) {
    let mut args = std::env::args().skip(1);
    let mut scale = 2.0;
    let mut theme = None;
    let (mut snap, mut tree, mut script) = (None, None, None);
    let mut state = (spec.init)();
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .unwrap_or_else(|| panic!("missing value for {flag}"));
        match flag.as_str() {
            "--snap" => snap = Some(value),
            "--tree" => tree = Some(value),
            "--script" => script = Some(value),
            "--scale" => scale = value.parse().expect("invalid scale"),
            "--theme" => theme = Some(value),
            "--scene" => {
                let (_, set) = spec
                    .scenes
                    .iter()
                    .find(|(name, _)| *name == value)
                    .unwrap_or_else(|| panic!("unknown scene {value}"));
                set(&mut state);
            }
            _ => panic!("unsupported Rune option: {flag}"),
        }
    }
    let headless = snap.is_some() || tree.is_some() || script.is_some();
    let dark = match theme.as_deref() {
        Some("light") => false,
        Some("dark") => true,
        _ => headless,
    };
    let mut rt = Runtime::new(state, spec.view, spec.size, Env::new(dark, scale));
    rt.on_key = spec.on_key;
    if !headless {
        let options = inuit_window::Options {
            size: spec.size,
            title: spec.title.into_owned(),
        };
        #[cfg(not(target_os = "linux"))]
        use inuit_window::show;
        #[cfg(target_os = "linux")]
        use inuit_window::show_with_origin as show;
        return show(options, Box::new(rt)).expect("cannot open Rune window");
    }
    rt.frame(0.0);
    if let Some(path) = script {
        let steps: Vec<Value> =
            serde_json::from_slice(&fs::read(path).expect("cannot read script"))
                .expect("expected a Rune script array");
        for step in steps {
            match step["type"].as_str() {
                Some("tap" | "click") => rt.click(step["key"].as_str().expect("expected a key")),
                Some("key") => {
                    let mods = script_mods(&step);
                    let key = match step["name"].as_str().expect("expected a key name") {
                        "Enter" => Key::Enter,
                        "Backspace" => Key::Backspace,
                        "Delete" => Key::Delete,
                        "Escape" => Key::Escape,
                        "Left" => Key::Left,
                        "Right" => Key::Right,
                        "Up" => Key::Up,
                        "Down" => Key::Down,
                        "Home" => Key::Home,
                        "End" => Key::End,
                        "Tab" => Key::Tab,
                        name if mods.cmd && name.len() == 1 => {
                            Key::Command(name.as_bytes()[0].to_ascii_lowercase() as char)
                        }
                        name if name.chars().count() == 1 => Key::Text(name.into()),
                        name => panic!("unsupported Rune key: {name}"),
                    };
                    let event = KeyEvent { key, mods };
                    if step["repeat"].as_bool().unwrap_or(false) {
                        rt.repeat_key(event);
                    } else {
                        rt.key(event);
                    }
                    rt.frame(0.);
                }
                _ => panic!("only keyed taps, clicks and key events are supported"),
            }
        }
    }
    let frame = rt.draw().expect("cannot draw Rune view");
    if let Some(path) = snap {
        inuit::write_png(
            &path,
            frame.layout.width as u32,
            frame.layout.height as u32,
            &inuit::software(&frame),
        )
        .expect("cannot write snapshot");
    }
    if let Some(path) = tree {
        fs::write(path, inuit::tree_json(&frame).to_string()).expect("cannot write tree");
    }
}

#[test]
fn ambiguous_press_keys_stay_clickable_without_stealing_keyboard_focus() {
    let mut rt = Runtime::new(
        String::new(),
        |_, _| {
            let button = |label| {
                crate::el()
                    .size(100., 30.)
                    .focusable(true)
                    .on_press(move |s: &mut String| s.push(label))
            };
            crate::col()
                .size(100., 240.)
                .child(button('a'))
                .child(button('b').key(""))
                .child(button('c').key("dup"))
                .child(button('d').key("dup"))
                .child(button('e').key("tracked"))
                .child(
                    button('f')
                        .key("tracked")
                        .on_key(|_: &mut String, _, _| false),
                )
                .child(button('g').key("tracked"))
                .child(button('h').key("unique"))
        },
        (100., 240.),
        Env::default(),
    );
    rt.frame(0.);
    for i in 0..8 {
        let y = 15. + 30. * i as f32;
        rt.pointer_down(10., y);
        rt.pointer_up(10., y);
        rt.frame(0.);
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
    }
    assert_eq!(rt.state, "aabcdeffghh");
    for _ in 0..3 {
        rt.key(Key::Tab.into());
        rt.frame(0.);
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
    }
    assert_eq!(rt.state, "aabcdeffghhafh");
}

#[test]
fn duplicate_parent_keys_do_not_route_a_press_to_another_unkeyed_button() {
    type State = (bool, String);
    let view = |(swap, _): &State, cx: &mut Cx<State>| {
        let panel = |name| {
            let parent = crate::col().key("panel").size(100., 30.);
            if *swap && (name == 'b') == cx.system_dark() {
                return parent;
            }
            parent.child(
                crate::el()
                    .size(100., 30.)
                    .focusable(true)
                    .on_press(move |s: &mut State| s.1.push(name)),
            )
        };
        crate::col()
            .size(100., 60.)
            .child(panel('a'))
            .child(panel('b'))
    };
    for (swap, expected) in [(false, "b"), (true, "")] {
        let mut rt = Runtime::new(
            (swap, String::new()),
            view,
            (100., 60.),
            Env::new(false, 1.),
        );
        rt.frame(0.);
        rt.pointer_down(40., 45.);
        if swap {
            rt.set_system_dark(true);
            rt.key(Key::Right.into());
        }
        rt.pointer_up(40., 45.);
        rt.frame(0.);
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state.1, expected);
    }
}

#[test]
fn a_detached_slot_with_duplicate_parents_tabs_from_the_edge() {
    let view = |_: &String, cx: &mut Cx<String>| {
        let button = |label: char| {
            crate::el()
                .key(label.to_string())
                .size(100., 30.)
                .focusable(true)
                .on_press(move |s: &mut String| s.push(label))
        };
        let panel = |key, label| {
            crate::col()
                .key(key)
                .size(100., 60.)
                .child(crate::el().size(100., 30.).focusable(true))
                .child(button(label))
        };
        crate::col()
            .size(100., 180.)
            .child(button('l'))
            .child(panel(if cx.system_dark() { "b" } else { "a" }, 'x'))
            .child(panel("b", 'y'))
            .child(button('r'))
    };
    for (mods, expected) in [(Mods::NONE, "l"), (Mods::SHIFT, "r")] {
        let mut rt = Runtime::new(String::new(), view, (100., 180.), Env::new(false, 1.));
        rt.frame(0.);
        rt.set_system_dark(true);
        rt.key(Key::Right.into());
        rt.pointer_down(40., 105.);
        rt.key(KeyEvent {
            key: Key::Tab,
            mods,
        });
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
        assert_eq!(rt.state, expected);
    }
}

#[test]
fn lost_slot_skips_a_newly_ambiguous_replacement_path() {
    let view = |_: &String, cx: &mut Cx<String>| {
        let button = |name| {
            crate::el()
                .size(100., 30.)
                .focusable(true)
                .on_press(move |s: &mut String| s.push(name))
        };
        let changed = cx.system_dark();
        crate::col()
            .size(100., 120.)
            .child(button('a').focusable(!changed))
            .child(
                crate::el()
                    .size(100., 30.)
                    .key(if changed { "b" } else { "other" }),
            )
            .child(button('b').key("b"))
            .child(button('c').key("c"))
    };
    let mut rt = Runtime::new(String::new(), view, (100., 120.), Env::new(false, 1.));
    rt.frame(0.);
    rt.key(Key::Tab.into());
    rt.frame(0.);
    rt.set_system_dark(true);
    rt.key(Key::Text(" ".into()).into());
    rt.frame(0.);
    assert_eq!(rt.state, "c");
}

#[test]
fn appearance_rebuilds_the_view_and_inuit_context_without_losing_a_press() {
    let mut rt = Runtime::new(
        0,
        |_, cx| {
            let mode = if cx.system_dark() { "dark" } else { "light" };
            let mut button = crate::el()
                .key("add")
                .size(80., 40.)
                .fill(crate::Color::srgb_u8(240, 224, 192))
                .on_press(|n: &mut i32| *n += 1)
                .child(crate::el().key(mode).size(4., 4.));
            // Only Inuit selects this fill, independently of the view's key.
            button.node["adaptive"] = json!([{"tier":0, "dark":true, "style":{
                "width":80, "height":40, "backgroundColor":"#112233"
            }}]);
            button
        },
        (80., 40.),
        Env::new(false, 2.),
    );
    rt.click("add");
    assert_eq!(rt.state, 1);
    assert!(rt.find("light").is_some());
    rt.pointer_down(40., 20.);
    rt.set_system_dark(true);
    assert!(rt.env().system_dark);
    assert_eq!(rt.env().scale, 2.);
    assert!(rt.frame(0.));
    assert!(rt.find("dark").is_some());
    let center = (40 * 160 + 80) * 4; // Device pixels, BGR plus an unused byte.
    assert_eq!(
        &inuit::software(&rt.draw().unwrap())[center..center + 3],
        &[51, 34, 17]
    );
    rt.set_system_dark(true);
    assert!(!rt.frame(0.));
    rt.pointer_up(40., 20.);
    rt.frame(0.);
    assert_eq!(rt.state, 2);
    rt.set_system_dark(false);
    assert!(rt.frame(0.));
    assert!(rt.find("light").is_some());
    assert_eq!(
        &inuit::software(&rt.draw().unwrap())[center..center + 3],
        &[192, 224, 240]
    );
    assert_eq!(rt.state, 2);
}

#[test]
fn repeat_belongs_to_one_queued_key() {
    let mut rt = Runtime::new(Vec::new(), |_, _| crate::el(), (80., 40.), Env::default());
    rt.on_key = Some(|events, event, tx| {
        events.push((event.clone(), tx.key_repeat()));
        !tx.key_repeat()
    });
    rt.frame(0.);
    let down = KeyEvent {
        key: Key::Down,
        mods: Mods::ALT,
    };
    rt.key(down.clone());
    rt.repeat_key(down.clone());
    rt.key(down.clone());
    assert!(rt.state.is_empty());
    assert!(rt.frame(0.));
    rt.repeat_key(Key::Enter.into());
    assert!(!rt.frame(0.));
    assert_eq!(
        rt.state,
        [
            (down.clone(), false),
            (down.clone(), true),
            (down, false),
            (Key::Enter.into(), true),
        ]
    );
}

#[test]
fn native_repeat_positions_include_ignored_inputs_and_reset_each_frame() {
    use inuit_window::Frames;
    let mut rt = Runtime::new(Vec::new(), |_, _| crate::el(), (80., 40.), Env::default());
    rt.on_key = Some(|events, _, tx| {
        events.push(tx.key_repeat());
        false
    });
    let down = Input::Key(inuit::Key::Down);
    let batch = [
        down.clone(),
        Input::Hover(None),
        down.clone(),
        down,
        Input::Text("q".into()),
    ];
    rt.frame_with_repeats(80., 40., 1., &batch, &[2, 4], &mut |_| {})
        .unwrap();
    Frames::frame(&mut rt, 80., 40., 1., &batch, &mut |_| {}).unwrap();
    assert_eq!(
        rt.state,
        [false, true, false, true, false, false, false, false]
    );
}

#[test]
fn native_down_hits_the_displayed_path_without_pressing_its_replacement() {
    use inuit_window::Frames;
    let mut rt = Runtime::new(
        String::new(),
        |log, _| {
            let id = if log.is_empty() { "old" } else { "new" };
            crate::el()
                .key(id)
                .size(80., 40.)
                .focusable(true)
                .on_press(move |s: &mut String| s.push_str(id))
        },
        (80., 40.),
        Env::default(),
    );
    rt.on_key = Some(|log, _, tx| {
        log.push_str(tx.focused().unwrap_or("-"));
        true
    });
    let send = |rt: &mut Runtime<String>, input: &[Input]| {
        Frames::frame(rt, 80., 40., 1., input, &mut |_| {}).unwrap();
    };
    send(&mut rt, &[]);
    let down = Input::PressDown(20., 15.);
    let up = Input::PressUp(20., 15.);
    send(
        &mut rt,
        &[Input::Text("h".into()), down.clone(), up.clone()],
    );
    send(&mut rt, &[Input::Text("z".into())]);
    assert_eq!(rt.state, "-old");
    send(&mut rt, &[down, up]);
    assert_eq!(rt.state, "-oldnew");
}

#[test]
fn native_down_keeps_the_first_layout_when_release_swaps_and_key_restores() {
    use inuit_window::Frames;
    let mut rt = Runtime::new(
        String::new(),
        |log, _| {
            let button = |id: &'static str| {
                crate::el()
                    .key(id)
                    .size(80., 30.)
                    .focusable(true)
                    .on_press(move |s: &mut String| s.push_str(id))
            };
            let ids = if log == "a" { ["b", "a"] } else { ["a", "b"] };
            crate::col().size(80., 60.).children(ids.map(button))
        },
        (80., 60.),
        Env::default(),
    );
    rt.on_key = Some(|log, _, tx| {
        log.push(':');
        log.push_str(tx.focused().unwrap_or("-"));
        true
    });
    Frames::frame(&mut rt, 80., 60., 1., &[], &mut |_| {}).unwrap();
    let down = Input::PressDown(20., 15.);
    let up = Input::PressUp(20., 15.);
    let batch = [
        down.clone(),
        up.clone(),
        Input::Text("l".into()),
        down,
        up,
        Input::Text("z".into()),
    ];
    Frames::frame(&mut rt, 80., 60., 1., &batch, &mut |_| {}).unwrap();
    assert_eq!(rt.state, "a:aa:a");
}

#[test]
fn window_keys_and_presses_keep_input_order() {
    use inuit_window::Frames;
    let mut rt = Runtime::new(
        String::new(),
        |_, _| {
            crate::el()
                .size(80., 40.)
                .on_press(|s: &mut String| s.push('!'))
        },
        (80., 40.),
        Env::new(false, 1.),
    );
    rt.on_key = Some(|s, event, _| {
        match &event.key {
            Key::Text(t) => s.push_str(t),
            Key::Enter => s.push('+'),
            Key::Escape => s.push('-'),
            _ => panic!("unexpected key"),
        }
        true
    });
    Frames::frame(
        &mut rt,
        80.,
        40.,
        1.,
        &[
            Input::Text("2".into()),
            Input::Tap(20., 20.),
            Input::Key(inuit::Key::Enter),
            Input::Pasted("ignored".into()),
            Input::Key(inuit::Key::Escape),
        ],
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(rt.state, "2!+-");
}

#[test]
#[cfg(target_os = "linux")]
fn linux_shortcuts_distinguish_primary_from_super_and_script_control() {
    use inuit_window::{Chord, Frames};
    let mut rt = Runtime::new(Vec::new(), |_, _| crate::el(), (80., 40.), Env::default());
    rt.on_key = Some(|events, event, _| {
        events.push(event.clone());
        false
    });
    let chord = |name| Input::Key(inuit::Key::Command(Chord::named(name)));
    Frames::frame(
        &mut rt,
        80.,
        40.,
        1.,
        &[
            chord("ctrl+a"),
            Input::Key(inuit::Key::SelectAll),
            chord("cmd+b"),
            chord("ctrl+alt+shift+right"),
            chord("ctrl+shift+1"),
            chord("ctrl+space"),
            chord("ctrl+f12"),
            Input::Text("x".into()),
            chord("ctrl+backspace"),
            chord("alt+delete"),
        ],
        &mut |_| {},
    )
    .unwrap();
    let primary = Mods {
        ctrl: true,
        ..Mods::CMD
    };
    assert_eq!(script_mods(&json!({"ctrl":true})), Mods::CTRL);
    assert_eq!(script_mods(&json!({"cmd":true})), primary);
    assert_eq!(rt.state.len(), 8);
    assert!(rt.state[0].is_command('A'));
    assert_eq!(rt.state[0].mods, primary);
    assert_eq!(
        rt.state[1],
        KeyEvent {
            key: Key::Text("b".into()),
            mods: Mods::LOGO
        }
    );
    assert_eq!(
        rt.state[2],
        KeyEvent {
            key: Key::Right,
            mods: Mods {
                alt: true,
                shift: true,
                ..primary
            }
        }
    );
    assert_eq!(rt.state[3].key, Key::Command('!'));
    assert_eq!(rt.state[4].key, Key::Text(" ".into()));
    assert!(rt.state[4].is_command(' '));
    assert_eq!(rt.state[5], Key::Text("x".into()).into());
    assert_eq!(
        rt.state[6],
        KeyEvent {
            key: Key::Backspace,
            mods: primary
        }
    );
    assert_eq!(
        rt.state[7],
        KeyEvent {
            key: Key::Delete,
            mods: Mods::ALT
        }
    );
}

#[test]
#[cfg(target_os = "linux")]
fn control_uses_layout_symbols_only_for_the_matching_press() {
    use inuit_window::{Chord, Frames, LinuxFrames};
    let mut rt = Runtime::new(Vec::new(), |_, _| crate::el(), (80., 40.), Env::default());
    rt.on_key = Some(|keys, event, tx| {
        keys.push((event.key.clone(), tx.key_repeat()));
        false
    });
    let chord = |name| Input::Key(inuit::Key::Command(Chord::named(name)));
    assert!(rt.linux_command(0, None));
    rt.linux_command(0, Some('A'));
    rt.linux_command(2, Some('/'));
    rt.linux_command(3, Some('Ö'));
    let batch = [
        chord("ctrl+q"),
        Input::Text("a".into()),
        chord("ctrl+shift+7"),
        chord("ctrl+shift+;"),
    ];
    Frames::frame(&mut rt, 80., 40., 1., &batch, &mut |_| {}).unwrap();
    rt.linux_command(0, Some('a'));
    rt.frame_with_repeats(80., 40., 1., &batch[..1], &[0], &mut |_| {})
        .unwrap();
    Frames::frame(&mut rt, 80., 40., 1., &batch[..1], &mut |_| {}).unwrap();
    assert_eq!(
        rt.state,
        [
            (Key::Command('a'), false),
            (Key::Text("a".into()), false),
            (Key::Command('/'), false),
            (Key::Command(';'), false),
            (Key::Command('a'), true),
            (Key::Command('q'), false),
        ]
    );
}

#[test]
fn navigation_preserves_shift_across_window_frames() {
    use inuit::Key as K;
    use inuit_window::Frames;
    let mut rt = Runtime::new(
        Vec::new(),
        |_, _| crate::el(),
        (80., 40.),
        Env::new(false, 1.),
    );
    rt.on_key = Some(|events, e, _| {
        events.push((e.key.clone(), e.mods));
        false
    });
    let shift = |pressed| {
        Input::Key(K::Modifier {
            modifier: "shift",
            pressed,
        })
    };
    Frames::frame(&mut rt, 80., 40., 1., &[shift(true)], &mut |_| {}).unwrap();
    Frames::frame(
        &mut rt,
        80.,
        40.,
        1.,
        &[
            Input::Key(K::Up),
            Input::Key(K::Backspace),
            Input::Key(K::Delete),
            shift(false),
            Input::Key(K::Delete),
            Input::Key(K::Backspace),
            Input::Key(K::Down),
            Input::Key(K::BackTab),
            Input::Key(K::Tab),
            Input::Key(K::Move {
                to: Move::Start,
                extend: true,
            }),
            Input::Key(K::Move {
                to: Move::Forward,
                extend: false,
            }),
        ],
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(
        rt.state,
        [
            (Key::Up, Mods::SHIFT),
            (Key::Backspace, Mods::SHIFT),
            (Key::Delete, Mods::SHIFT),
            (Key::Delete, Mods::NONE),
            (Key::Backspace, Mods::NONE),
            (Key::Down, Mods::NONE),
            (Key::Tab, Mods::SHIFT),
            (Key::Tab, Mods::NONE),
            (Key::Home, Mods::SHIFT),
            (Key::Right, Mods::NONE),
        ]
    );
}

#[test]
fn centered_auto_text_keeps_its_measured_width_on_overflow() {
    use crate::{el, row, text};
    let centers = |width| {
        let mut rt = Runtime::new(
            (),
            |_, _| {
                row()
                    .w_full()
                    .h_full()
                    .center()
                    .child(el().key("box").size(240., 60.))
                    .child(text("Changed today").key("label"))
            },
            (width, 120.),
            Env::new(false, 2.),
        );
        rt.frame(0.);
        (rt.find("box").unwrap(), rt.find("label").unwrap())
    };
    let (wide, _) = centers(400.);
    let (narrow, label) = centers(240.);
    assert!((wide.0 - narrow.0 - 80.).abs() < 0.01);
    assert_eq!(label, (240., 60.));
}

#[test]
fn adding_press_handlers_preserves_unstyled_and_square_boxes() {
    use crate::{Color, el, row};
    let mut rt = Runtime::new(
        false,
        |active, _| {
            let mut plain = el().key("plain").size(40., 32.);
            let mut square = el().size(40., 32.).fill(Color::srgb_u8(18, 34, 56));
            if *active {
                plain = plain.on_press(|active: &mut bool| *active = false);
                square = square.on_press(|active: &mut bool| *active = false);
            }
            row()
                .w_full()
                .h_full()
                .fill(Color::srgb_u8(240, 217, 190))
                .child(plain)
                .child(square)
                .child(
                    el().key("enable")
                        .size(40., 32.)
                        .on_press(|active: &mut bool| *active = true),
                )
        },
        (120., 32.),
        Env::new(false, 1.),
    );
    rt.frame(0.);
    let before = inuit::software(&rt.draw().unwrap());
    rt.click("enable");
    assert!(rt.state);
    let after = inuit::software(&rt.draw().unwrap());
    assert!(before == after, "on_press changed the box pixels");
    rt.click("plain");
    assert!(!rt.state);
}

#[test]
fn a_press_belongs_to_the_layout_that_received_it() {
    use crate::{el, row};
    use inuit::Input::{Drag, PressDown, PressUp, Tap};
    use inuit_window::Frames;

    let mut rt = Runtime::new(
        0,
        |_, _| {
            row().w_full().center().child(
                el().key("wide")
                    .size(160., 40.)
                    .on_press(|n: &mut i32| *n += 1),
            )
        },
        (100., 40.),
        Env::new(false, 1.),
    );
    let send = |rt: &mut Runtime<i32>, width, scale, events: &[Input]| {
        Frames::frame(rt, width, 40., scale, events, &mut |_| {}).unwrap();
    };
    // The box extends past the viewport. Its clipped portion must not be clickable.
    send(&mut rt, 100., 1., &[PressDown(50., 20.), PressUp(110., 20.)]);
    send(&mut rt, 100., 1., &[Tap(110., 20.), PressDown(50., 20.)]);
    assert_eq!(rt.state, 0);
    send(&mut rt, 200., 1., &[PressUp(50., 20.), PressDown(60., 20.)]);
    assert_eq!(rt.find("wide"), Some((100., 20.)));
    send(&mut rt, 200., 2., &[PressUp(120., 40.)]);
    assert_eq!(rt.state, 0);
    send(
        &mut rt,
        200.,
        2.,
        &[
            PressDown(120., 40.),
            Drag(390., 40.),
            Drag(120., 40.),
            PressUp(120., 40.),
            PressDown(120., 40.),
            PressUp(390., 40.),
            Tap(300., 40.),
        ],
    );
    assert_eq!(rt.state, 2);
}

#[test]
fn a_large_view_takes_more_working_memory_without_repeating_a_callback() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    struct State {
        large: bool,
        presses: usize,
    }
    static VIEWS: AtomicUsize = AtomicUsize::new(0);
    fn rows(count: usize) -> El {
        col().children((0..count).map(|_| {
            row()
                .size(4000., 12.)
                .children((0..100).map(|_| el().size(10., 10.)))
        }))
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        VIEWS.fetch_add(1, Relaxed);
        // Six thousand plain nodes need about four times the memory a host starts with.
        let body = if s.large {
            rows(60)
        } else {
            el().key("small").size(10., 10.)
        };
        col()
            .size(4000., 4000.)
            .child(
                row()
                    .size(4000., 40.)
                    .child(
                        el().key("change")
                            .size(60., 30.)
                            .on_press(|s: &mut State| s.large = !s.large),
                    )
                    .child(
                        el().key("count")
                            .size(60., 30.)
                            .focusable(true)
                            .on_press(|s: &mut State| s.presses += 1),
                    ),
            )
            .child(body)
    }
    let mut rt = Runtime::new(
        State {
            large: true,
            presses: 0,
        },
        view,
        (4000., 200.),
        Env::default(),
    );
    let mut draws = 0;
    // A tap on the large view, on the path a desktop window takes.
    Frames::frame(
        &mut rt,
        4000.,
        200.,
        1.,
        &[Input::Tap(90., 15.)],
        &mut |_| draws += 1,
    )
    .unwrap();
    assert_eq!(
        (draws, rt.state.presses),
        (1, 1),
        "the tap was drawn or handled more than once"
    );
    rt.click("change");
    assert!(!rt.state.large && rt.find("small").is_some());
    rt.click("change");
    assert!(
        rt.state.large && rt.find("small").is_none(),
        "the large view did not come back"
    );
    rt.click("count");
    assert_eq!(
        (rt.state.presses, VIEWS.load(Relaxed)),
        (2, 5),
        "each change built the view once and each press ran once"
    );
}

#[test]
fn a_view_of_24000_nodes_fits_in_the_largest_working_memory() {
    use crate::{col, el, row};
    // Reading a view this large needs more memory than a host starts with.
    let view = |_: &(), _: &mut Cx<()>| {
        col().children((0..240).map(|_| {
            row()
                .size(4000., 12.)
                .children((0..100).map(|_| el().size(10., 10.)))
        }))
    };
    let mut rt = Runtime::new((), view, (4000., 200.), Env::default());
    assert!(rt.frame(0.));
}

#[test]
#[should_panic(expected = "cannot lay out Rune view: \"the arena is full")]
fn a_view_beyond_the_largest_working_memory_still_fails() {
    use crate::{col, el, row};
    // Thirty-six thousand plain nodes need more memory than the largest room.
    let view = |_: &(), _: &mut Cx<()>| {
        col().children((0..360).map(|_| {
            row()
                .size(4000., 12.)
                .children((0..100).map(|_| el().size(10., 10.)))
        }))
    };
    let mut rt = Runtime::new((), view, (4000., 200.), Env::default());
    rt.frame(0.);
}

#[test]
fn a_window_frame_reports_a_view_that_cannot_be_measured_instead_of_panicking() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    struct State {
        rows: usize,
    }
    static VIEWS: AtomicUsize = AtomicUsize::new(0);
    fn view(s: &State, _: &mut Cx<State>) -> El {
        VIEWS.fetch_add(1, Relaxed);
        col()
            .size(4000., 4000.)
            .child(el().key("grow").size(80., 30.).focusable(true))
            .children((0..s.rows).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let mut rt = Runtime::new(State { rows: 0 }, view, (4000., 200.), Env::default());
    // Enter makes the view larger than the largest room and asks for focus,
    // which lays the new view out before the frame is drawn.
    rt.on_key = Some(|s: &mut State, event: &KeyEvent, tx: &mut Tx| {
        s.rows = if event.key == Key::Enter { 360 } else { 0 };
        tx.focus("grow", true);
        true
    });
    let mut draws = 0;
    let frame = |rt: &mut Runtime<State>, input: &[Input], draws: &mut usize| {
        Frames::frame(rt, 4000., 200., 1., input, &mut |_| *draws += 1)
    };
    frame(&mut rt, &[], &mut draws).unwrap();
    assert_eq!(draws, 1);
    let error = frame(&mut rt, &[Input::Key(inuit::Key::Enter)], &mut draws).unwrap_err();
    assert!(error.contains("the arena is full"), "{error}");
    assert_eq!(
        (draws, VIEWS.load(Relaxed)),
        (1, 2),
        "nothing was drawn and the view was built once more"
    );
    frame(&mut rt, &[Input::Text("r".into())], &mut draws).unwrap();
    assert_eq!(
        (draws, rt.state.rows),
        (2, 0),
        "a view that fits again is drawn"
    );
}

#[test]
fn a_pointer_on_a_view_that_cannot_be_laid_out_hits_nothing() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        rows: usize,
        presses: usize,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        col()
            .size(4000., 4000.)
            .child(
                el().key("grow")
                    .size(80., 30.)
                    .focusable(true)
                    .on_press(|s: &mut State| s.presses += 1),
            )
            .children((0..s.rows).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let mut rt = Runtime::new(
        State {
            rows: 0,
            presses: 0,
        },
        view,
        (4000., 200.),
        Env::default(),
    );
    rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
        s.rows = if event.key == Key::Enter { 360 } else { 0 };
        true
    });
    let mut draws = 0;
    let mut frame = |rt: &mut Runtime<State>, input: &[Input]| {
        Frames::frame(rt, 4000., 200., 1., input, &mut |_| draws += 1)
    };
    frame(&mut rt, &[]).unwrap();
    assert!(
        frame(&mut rt, &[Input::Key(inuit::Key::Enter)])
            .unwrap_err()
            .contains("the arena is full")
    );
    // The view is still too large, so the press has nothing to hit.
    let error = frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap_err();
    assert!(error.contains("the arena is full"), "{error}");
    assert_eq!(rt.state.presses, 0, "the press reached a handler");
    frame(&mut rt, &[Input::Text("r".into())]).unwrap();
    frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
    assert_eq!(rt.state.presses, 1, "a later press ran once");
}

#[test]
fn a_release_after_the_view_grew_too_large_activates_no_control() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        rows: usize,
        grow: usize,
        other: usize,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        col()
            .size(4000., 4000.)
            .child(
                row()
                    .size(4000., 40.)
                    .child(
                        el().key("grow")
                            .size(80., 30.)
                            .on_press(|s: &mut State| s.grow += 1),
                    )
                    .child(
                        el().key("other")
                            .size(80., 30.)
                            .on_press(|s: &mut State| s.other += 1),
                    ),
            )
            .children((0..s.rows).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let mut rt = Runtime::new(
        State {
            rows: 0,
            grow: 0,
            other: 0,
        },
        view,
        (4000., 200.),
        Env::default(),
    );
    rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
        s.rows = if event.key == Key::Enter { 360 } else { 0 };
        true
    });
    let mut draws = 0;
    let mut frame = |rt: &mut Runtime<State>, input: &[Input]| {
        Frames::frame(rt, 4000., 200., 1., input, &mut |_| draws += 1)
    };
    frame(&mut rt, &[]).unwrap();
    frame(&mut rt, &[Input::PressDown(15., 15.)]).unwrap();
    // The held press survives while the view grows too large to be laid out.
    rt.key(KeyEvent {
        key: Key::Enter,
        mods: Mods::NONE,
    });
    assert!(
        frame(&mut rt, &[])
            .unwrap_err()
            .contains("the arena is full")
    );
    let error = frame(&mut rt, &[Input::PressUp(100., 15.)]).unwrap_err();
    assert!(error.contains("the arena is full"), "{error}");
    assert_eq!(
        (rt.state.grow, rt.state.other),
        (0, 0),
        "a stale press activated a control"
    );
    frame(&mut rt, &[Input::Text("r".into())]).unwrap();
    frame(&mut rt, &[Input::Tap(100., 15.)]).unwrap();
    assert_eq!(
        (rt.state.grow, rt.state.other),
        (0, 1),
        "only the fresh press ran"
    );
}

#[test]
fn a_screen_past_the_largest_size_is_refused_without_being_called_a_full_arena() {
    use inuit_window::Frames;
    let view = |_: &(), _: &mut Cx<()>| crate::el().size(10., 10.);
    let mut rt = Runtime::new((), view, (70_000_000., 200.), Env::default());
    let error = Frames::frame(&mut rt, 70_000_000., 200., 1., &[], &mut |_| {}).unwrap_err();
    assert!(error.contains("not a usable number of pixels"), "{error}");
}

#[test]
#[should_panic(expected = "cannot lay out Rune view: \"the document is not valid JSON: TooDeep\"")]
fn a_view_nested_too_deep_is_still_refused_as_such() {
    use crate::{El, col, el};
    fn view(_: &(), _: &mut Cx<()>) -> El {
        let mut node = col().size(200., 60.);
        for _ in 0..40 {
            node = col()
                .focus_group()
                .size(200., 200.)
                .child(el().size(10., 10.))
                .child(node);
        }
        col().size(1000., 1000.).child(node)
    }
    let mut rt = Runtime::new((), view, (1000., 1000.), Env::default());
    rt.frame(0.);
}

#[test]
fn a_release_does_not_act_on_a_view_that_cannot_be_drawn() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        rows: usize,
        presses: usize,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        col()
            .size(4000., 4000.)
            .child(
                el().key("old")
                    .size(80., 30.)
                    .focusable(true)
                    .on_press(|s: &mut State| s.presses += 1),
            )
            .children((0..s.rows).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    for batched in [false, true] {
        let mut rt = Runtime::new(
            State {
                rows: 0,
                presses: 0,
            },
            view,
            (4000., 200.),
            Env::default(),
        );
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
            if let Key::Text(text) = &event.key {
                s.rows = if text == "big" { 360 } else { 0 };
            }
            true
        });
        let frame = |rt: &mut Runtime<State>, input: &[Input]| {
            Frames::frame(rt, 4000., 200., 1., input, &mut |_| {})
        };
        let (down, up, big) = (
            Input::PressDown(15., 15.),
            Input::PressUp(15., 15.),
            Input::Text("big".into()),
        );
        if batched {
            assert!(frame(&mut rt, &[down, big, up]).is_err());
        } else {
            frame(&mut rt, &[down]).unwrap();
            assert!(frame(&mut rt, &[big]).is_err());
            assert!(frame(&mut rt, &[up]).is_err());
        }
        assert_eq!(
            rt.state.presses, 0,
            "a release acted on a view that could not be drawn, batched {batched}"
        );
        frame(&mut rt, &[Input::Text("small".into())]).unwrap();
        frame(&mut rt, &[]).unwrap();
        frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
        assert_eq!(
            rt.state.presses, 1,
            "only the fresh tap ran, batched {batched}"
        );
    }
}

#[test]
fn a_press_before_a_redraw_hits_nothing_unseen() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        rows: usize,
        replace: bool,
        presses: Vec<&'static str>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        let id = if s.replace { "replacement" } else { "old" };
        col()
            .size(4000.0, 4000.0)
            .child(
                el().key(id)
                    .size(80., 30.)
                    .on_press(move |s: &mut State| s.presses.push(id)),
            )
            .children((0..s.rows).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let mut rt = Runtime::new(
        State {
            rows: 0,
            replace: false,
            presses: Vec::new(),
        },
        view,
        (4000., 200.),
        Env::default(),
    );
    rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
        if let Key::Text(text) = &event.key {
            if text == "big" {
                s.rows = 360;
                s.replace = true;
            } else {
                s.rows = 0;
            }
        }
        true
    });
    let frame = |rt: &mut Runtime<State>, input: &[Input]| {
        Frames::frame(rt, 4000., 200., 1., input, &mut |_| {})
    };
    frame(&mut rt, &[]).unwrap();
    assert!(frame(&mut rt, &[Input::Text("big".into())]).is_err());
    // The replacement has not been drawn. A press in the same batch as the recovery must not hit it.
    frame(
        &mut rt,
        &[Input::Text("small".into()), Input::Tap(15., 15.)],
    )
    .unwrap();
    assert!(
        rt.state.presses.is_empty(),
        "a press hit a control that was never drawn"
    );
    frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
    assert_eq!(rt.state.presses, ["replacement"]);
}

#[test]
fn a_view_is_measured_again_after_a_frame_that_could_not_measure_it() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    struct State {
        rows: usize,
    }
    static VIEWS: AtomicUsize = AtomicUsize::new(0);
    fn view(s: &State, _: &mut Cx<State>) -> El {
        VIEWS.fetch_add(1, Relaxed);
        col()
            .size(4000., 4000.)
            .child(el().key("peer").size(80., 30.).focusable(true))
            .children((0..s.rows).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let mut rt = Runtime::new(State { rows: 0 }, view, (4000., 200.), Env::default());
    rt.on_key = Some(|s: &mut State, event: &KeyEvent, tx: &mut Tx| {
        if let Key::Text(text) = &event.key {
            s.rows = if text == "big" { 360 } else { 0 };
        }
        tx.focus("peer", true);
        true
    });
    let frame = |rt: &mut Runtime<State>, input: &[Input]| {
        Frames::frame(rt, 4000., 200., 1., input, &mut |_| {})
    };
    frame(&mut rt, &[]).unwrap();
    assert!(frame(&mut rt, &[Input::Text("big".into())]).is_err());
    // The focus of a view that could not be measured is measured on the next frame, so the view is built once more.
    let built = VIEWS.load(Relaxed);
    assert!(frame(&mut rt, &[]).is_err());
    assert_eq!(VIEWS.load(Relaxed), built + 1);
}

#[test]
fn a_press_on_the_drawn_view_follows_the_control_it_names() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        order: usize,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        col()
            .size(4000., 4000.)
            .child(
                row()
                    .size(400., 40.)
                    .children(["ABC", "BCA", "CAB"][s.order].chars().map(|id| {
                        el().key(id.to_string())
                            .size(80., 30.)
                            .focusable(true)
                            .on_key(move |s: &mut State, event: &KeyEvent, tx: &mut Tx| {
                                if event.key == Key::Enter {
                                    s.actions.push(format!(
                                        "enter:{id}:{}",
                                        tx.focused().unwrap_or("-")
                                    ));
                                }
                                event.key == Key::Enter
                            })
                            .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
                    })),
            )
            .children((0..if s.order == 1 { 360 } else { 0 }).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let mut rt = Runtime::new(
        State {
            order: 0,
            actions: Vec::new(),
        },
        view,
        (4000., 200.),
        Env::default(),
    );
    rt.on_key = Some(|s: &mut State, event: &KeyEvent, tx: &mut Tx| {
        if let Key::Text(text) = &event.key {
            match text.as_str() {
                "fail" => s.order = 1,
                "recover" => s.order = 2,
                _ => tx.live_only(),
            }
        }
        matches!(event.key, Key::Text(_))
    });
    let frame = |rt: &mut Runtime<State>, input: &[Input]| {
        Frames::frame(rt, 4000., 200., 1., input, &mut |_| {})
    };
    frame(&mut rt, &[]).unwrap();
    frame(&mut rt, &[Input::Key(inuit::Key::Tab)]).unwrap();
    frame(&mut rt, &[Input::Key(inuit::Key::Enter)]).unwrap();
    assert_eq!(rt.state.actions, ["enter:A:A"]);
    // The next view is too large to be drawn, so the one showing ABC stays on screen.
    assert!(frame(&mut rt, &[Input::Text("fail".into())]).is_err());
    // A press on the A that is still shown, in the same batch as the recovery, names A in the new view.
    frame(
        &mut rt,
        &[
            Input::Text("recover".into()),
            Input::PressDown(15., 15.),
            Input::PressUp(15., 15.),
        ],
    )
    .unwrap();
    frame(
        &mut rt,
        &[
            Input::Key(inuit::Key::Enter),
            Input::Key(inuit::Key::Tab),
            Input::Key(inuit::Key::Enter),
        ],
    )
    .unwrap();
    assert_eq!(
        rt.state.actions,
        ["enter:A:A", "press:A", "enter:A:A", "enter:B:B"]
    );
    // After the redraw the same position holds C, and a click there is C's.
    frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
    assert_eq!(rt.state.actions.last().unwrap(), "press:C");
}

#[test]
fn a_view_kept_for_a_later_press_stays_until_a_newer_view_is_drawn() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        order: usize,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        col()
            .size(4000., 4000.)
            .child(
                row()
                    .size(400., 40.)
                    .children(["AB", "AB", "CBA"][s.order].chars().map(|id| {
                        el().key(id.to_string())
                            .size(80., 30.)
                            .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
                    })),
            )
            .children((0..if s.order == 1 { 360 } else { 0 }).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    // A press on A, and one on the blank space to the right of B.
    for x in [15., 175.] {
        let mut rt = Runtime::new(
            State {
                order: 0,
                actions: Vec::new(),
            },
            view,
            (4000., 200.),
            Env::default(),
        );
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
            if let Key::Text(text) = &event.key {
                // "fail" makes the view too large to be drawn. Any other text recovers.
                s.order = if text == "fail" { 1 } else { 2 };
            }
            matches!(event.key, Key::Text(_))
        });
        let frame = |rt: &mut Runtime<State>, input: &[Input]| {
            Frames::frame(rt, 4000., 200., 1., input, &mut |_| {})
        };
        frame(&mut rt, &[]).unwrap();
        // The rebuild precedes the press, and the frame cannot draw the newer view.
        let error = frame(
            &mut rt,
            &[Input::Text("fail".into()), Input::PressDown(x, 15.)],
        )
        .unwrap_err();
        assert!(error.contains("the arena is full"), "{error}");
        // The next frame cannot draw it either.
        assert!(frame(&mut rt, &[Input::Text("fail".into())]).is_err());
        // AB is still on screen. A press names A there and nothing in the blank
        // space, though CBA has C and A at those positions.
        frame(
            &mut rt,
            &[
                Input::PressUp(x, 15.),
                Input::Text("recover".into()),
                Input::PressDown(x, 15.),
                Input::PressUp(x, 15.),
            ],
        )
        .unwrap();
        let shown = if x == 15. {
            vec!["press:A".to_string()]
        } else {
            Vec::new()
        };
        assert_eq!(rt.state.actions, shown, "before the redraw at x={x}");
        // Once CBA is drawn, the same positions hold C and A.
        frame(&mut rt, &[Input::Tap(x, 15.)]).unwrap();
        let mut drawn = shown;
        drawn.push(format!("press:{}", if x == 15. { "C" } else { "A" }));
        assert_eq!(rt.state.actions, drawn, "after the redraw at x={x}");
    }
}

#[test]
fn a_press_on_the_drawn_view_hits_it_where_it_was_drawn() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        order: usize,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        let ids = ["ABC", "CAB", "CBA", "BCA"][s.order];
        col()
            .w_full()
            .h(5000.)
            .child(
                row()
                    .w_full()
                    .h(40.)
                    .center()
                    .children(ids.chars().map(|id| {
                        el().key(id.to_string())
                            .size(80., 30.)
                            .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
                    })),
            )
            .children(
                (0..if matches!(s.order, 1 | 2) { 360 } else { 0 }).map(|_| {
                    row()
                        .size(4000., 12.)
                        .children((0..100).map(|_| el().size(10., 10.)))
                }),
            )
    }
    // The window narrows to 240, the scale doubles, or both.
    for (width, scale) in [(240., 1.), (400., 2.), (240., 2.)] {
        let mut rt = Runtime::new(
            State {
                order: 0,
                actions: Vec::new(),
            },
            view,
            (400., 200.),
            Env::default(),
        );
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
            if let Key::Text(text) = &event.key {
                s.order = match text.as_str() {
                    "one" => 1,
                    "two" => 2,
                    _ => 3,
                };
            }
            matches!(event.key, Key::Text(_))
        });
        let frame = |rt: &mut Runtime<State>, width: f32, scale: f32, input: &[Input]| {
            Frames::frame(rt, width, 200., scale, input, &mut |_| {})
        };
        // Centered in 400, A is at x=120.
        frame(&mut rt, 400., 1., &[]).unwrap();
        assert_eq!(rt.find("A"), Some((120., 20.)));
        // Two views in a row cannot be drawn. The window changes between them.
        assert!(frame(&mut rt, 400., 1., &[Input::Text("one".into())]).is_err());
        assert!(frame(&mut rt, width, scale, &[Input::Text("two".into())]).is_err());
        // ABC is still on screen where it was drawn. The place of A is B's or C's
        // in the newer view, which centers itself in the new width.
        frame(
            &mut rt,
            width,
            scale,
            &[
                Input::Text("recover".into()),
                Input::Tap(120. * scale, 20. * scale),
            ],
        )
        .unwrap();
        assert_eq!(
            rt.state.actions,
            ["press:A"],
            "before the redraw at width {width} and scale {scale}"
        );
        let other = if width == 240. { "C" } else { "B" };
        assert_eq!(rt.find(other), Some((120., 20.)));
        frame(
            &mut rt,
            width,
            scale,
            &[Input::Tap(120. * scale, 20. * scale)],
        )
        .unwrap();
        assert_eq!(
            rt.state.actions,
            ["press:A".to_string(), format!("press:{other}")],
            "after the redraw at width {width} and scale {scale}"
        );
    }
}

#[test]
fn a_press_follows_a_resize_once_the_view_is_drawn_for_it() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    #[derive(Default)]
    struct State {
        actions: Vec<String>,
    }
    fn view(_: &State, _: &mut Cx<State>) -> El {
        col()
            .w_full()
            .h(5000.)
            .child(
                row()
                    .w_full()
                    .h(40.)
                    .center()
                    .children(["A", "B", "C"].map(|id| {
                        el().key(id.to_string())
                            .size(80., 30.)
                            .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
                    })),
            )
    }
    let mut rt = Runtime::new(State::default(), view, (400., 200.), Env::default());
    let frame = |rt: &mut Runtime<State>, width: f32, scale: f32, input: &[Input]| {
        Frames::frame(rt, width, 200., scale, input, &mut |_| {})
    };
    // Centered in 400, A is at x=120. Once the window narrows to 240 and the
    // view is drawn for it, A is at x=40 and B is at x=120.
    frame(&mut rt, 400., 1., &[]).unwrap();
    frame(&mut rt, 240., 1., &[]).unwrap();
    assert_eq!(rt.find("A"), Some((40., 20.)));
    frame(&mut rt, 240., 1., &[Input::Tap(120., 20.)]).unwrap();
    // Doubling the scale keeps each control's place and doubles its input coordinates.
    frame(&mut rt, 240., 2., &[]).unwrap();
    assert_eq!(rt.find("A"), Some((40., 20.)));
    frame(&mut rt, 240., 2., &[Input::Tap(80., 40.)]).unwrap();
    // Widening back to 400 at that scale centers A at x=120 again.
    frame(&mut rt, 400., 2., &[]).unwrap();
    assert_eq!(rt.find("A"), Some((120., 20.)));
    frame(&mut rt, 400., 2., &[Input::Tap(240., 40.)]).unwrap();
    assert_eq!(rt.state.actions, ["press:B", "press:A", "press:A"]);
}

#[test]
fn a_moved_release_follows_the_drawn_bounds_of_the_captured_control() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        order: usize,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        let ids = ["ABC", "CAB", "CBA", "BCA"][s.order];
        col()
            .w_full()
            .h(5000.)
            .child(
                row()
                    .w_full()
                    .h(40.)
                    .center()
                    .children(ids.chars().map(|id| {
                        el().key(id.to_string())
                            .size(80., 30.)
                            .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
                    })),
            )
            .children(
                (0..if matches!(s.order, 1 | 2) { 360 } else { 0 }).map(|_| {
                    row()
                        .size(4000., 12.)
                        .children((0..100).map(|_| el().size(10., 10.)))
                }),
            )
    }
    // Where the pointer is released after a press at x=120, whether that presses
    // the control, and whether the pointer first went to x=200 and came back.
    for (up, fires, leaves) in [
        (121., true, false),
        (200., false, false),
        (40., false, false),
        (120., true, true),
    ] {
        let mut rt = Runtime::new(
            State {
                order: 0,
                actions: Vec::new(),
            },
            view,
            (400., 200.),
            Env::default(),
        );
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
            if let Key::Text(text) = &event.key {
                s.order = match text.as_str() {
                    "one" => 1,
                    "two" => 2,
                    "reorder" => 3,
                    _ => 0,
                };
            }
            matches!(event.key, Key::Text(_))
        });
        let frame = |rt: &mut Runtime<State>, width: f32, scale: f32, input: &[Input]| {
            Frames::frame(rt, width, 200., scale, input, &mut |_| {})
        };
        // Centered in 400, A is at x=120.
        frame(&mut rt, 400., 1., &[]).unwrap();
        // Each row is one frame: its key, whether it can be drawn, and the
        // control at x=120 in the view on screen when the press comes.
        for (width, scale, key, drawn, control) in [
            (400., 1., "stay", true, "A"),
            (400., 1., "reorder", true, "A"),
            (400., 1., "restore", true, "B"),
            (240., 2., "one", false, ""),
            (240., 2., "restore", true, "A"),
            (240., 2., "stay", true, "B"),
            (400., 1., "two", false, ""),
            (400., 1., "restore", true, "B"),
            (400., 1., "stay", true, "A"),
        ] {
            if !drawn {
                assert!(frame(&mut rt, width, scale, &[Input::Text(key.into())]).is_err());
                continue;
            }
            let mut events = vec![
                Input::Text(key.into()),
                Input::PressDown(120. * scale, 20. * scale),
            ];
            if leaves {
                events.extend([
                    Input::Drag(200. * scale, 20. * scale),
                    Input::Drag(120. * scale, 20. * scale),
                ]);
            }
            events.push(Input::PressUp(up * scale, 20. * scale));
            frame(&mut rt, width, scale, &events).unwrap();
            let want = if fires {
                vec![format!("press:{control}")]
            } else {
                Vec::new()
            };
            assert_eq!(
                rt.state.actions, want,
                "width {width}, scale {scale}, key {key}, release at x={up}"
            );
            rt.state.actions.clear();
        }
    }
}

#[test]
fn a_release_activates_no_control_that_retired_or_was_replaced_since_the_press() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        order: usize,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        // A retires in the second view. In the third, D takes the place of B.
        let ids = ["ABC", "BC", "ADC"][s.order];
        col()
            .w_full()
            .h(5000.)
            .child(
                row()
                    .w_full()
                    .h(40.)
                    .center()
                    .children(ids.chars().map(|id| {
                        el().key(id.to_string())
                            .size(80., 30.)
                            .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
                    })),
            )
    }
    // A retires while the button is held, in the same batch or in a later frame.
    for later in [false, true] {
        let mut rt = Runtime::new(
            State {
                order: 0,
                actions: Vec::new(),
            },
            view,
            (400., 200.),
            Env::default(),
        );
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
            if let Key::Text(text) = &event.key {
                s.order = if text == "retire" { 1 } else { 2 };
            }
            matches!(event.key, Key::Text(_))
        });
        let frame = |rt: &mut Runtime<State>, input: &[Input]| {
            Frames::frame(rt, 400., 200., 1., input, &mut |_| {})
        };
        // Centered in 400, A is at x=120 and B at x=200.
        frame(&mut rt, &[]).unwrap();
        frame(&mut rt, &[Input::PressDown(120., 20.)]).unwrap();
        if later {
            frame(&mut rt, &[Input::Text("retire".into())]).unwrap();
        }
        frame(
            &mut rt,
            &[Input::Text("retire".into()), Input::PressUp(121., 20.)],
        )
        .unwrap();
        assert!(
            rt.state.actions.is_empty(),
            "A retired, later frame {later}: {:?}",
            rt.state.actions
        );
        // A is gone. A new press at its place reaches B, which is drawn there.
        frame(&mut rt, &[Input::Tap(120., 20.)]).unwrap();
        assert_eq!(rt.state.actions, ["press:B"], "later frame {later}");

        // D takes the place of B while the button is held.
        let mut rt = Runtime::new(
            State {
                order: 0,
                actions: Vec::new(),
            },
            view,
            (400., 200.),
            Env::default(),
        );
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
            if let Key::Text(text) = &event.key
                && text == "replace"
            {
                s.order = 2;
            }
            matches!(event.key, Key::Text(_))
        });
        frame(&mut rt, &[]).unwrap();
        frame(&mut rt, &[Input::PressDown(200., 20.)]).unwrap();
        if later {
            frame(&mut rt, &[Input::Text("replace".into())]).unwrap();
        }
        frame(
            &mut rt,
            &[Input::Text("replace".into()), Input::PressUp(201., 20.)],
        )
        .unwrap();
        assert!(
            rt.state.actions.is_empty(),
            "B replaced, later frame {later}: {:?}",
            rt.state.actions
        );
        frame(&mut rt, &[Input::Tap(200., 20.)]).unwrap();
        assert_eq!(rt.state.actions, ["press:D"], "later frame {later}");
    }
}

#[test]
fn a_resize_ends_a_held_press_and_the_next_one_follows_the_new_geometry() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    #[derive(Default)]
    struct State {
        actions: Vec<String>,
    }
    fn view(_: &State, _: &mut Cx<State>) -> El {
        col()
            .w_full()
            .h(5000.)
            .child(
                row()
                    .w_full()
                    .h(40.)
                    .center()
                    .children(["A", "B", "C"].map(|id| {
                        el().key(id.to_string())
                            .size(80., 30.)
                            .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
                    })),
            )
    }
    let mut rt = Runtime::new(State::default(), view, (400., 200.), Env::default());
    let frame = |rt: &mut Runtime<State>, width: f32, input: &[Input]| {
        Frames::frame(rt, width, 200., 1., input, &mut |_| {})
    };
    // Centered in 400, A is at x=120.
    frame(&mut rt, 400., &[]).unwrap();
    frame(&mut rt, 400., &[Input::PressDown(120., 20.)]).unwrap();
    // The window narrows while the button is held. The press ends with no release.
    frame(&mut rt, 240., &[Input::PressUp(120., 20.)]).unwrap();
    assert!(rt.state.actions.is_empty(), "{:?}", rt.state.actions);
    // B is at x=120 in the view drawn for the new width, and the next press is B's.
    frame(&mut rt, 240., &[Input::Tap(120., 20.)]).unwrap();
    assert_eq!(rt.state.actions, ["press:B"]);
}

#[test]
fn a_tap_after_a_rebuild_in_the_same_frame_hits_the_drawn_layout() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        order: usize,
        large: bool,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        // ABC, BCA after a swap, and CAB on recovery. The second BCA has more
        // rows than the host can lay out.
        let ids = ["ABC", "BCA", "BCA", "CAB"][s.order];
        col()
            .w_full()
            .h(5000.)
            .child(
                row()
                    .w_full()
                    .h(40.)
                    .center()
                    .children(ids.chars().map(move |id| {
                        el().key(id.to_string())
                            .size(80., 30.)
                            .focusable(true)
                            .on_press(move |s: &mut State| {
                                s.actions.push(format!("press:{id}"));
                                // Pressing the first control swaps the other two.
                                if id == 'B' && s.order == 0 {
                                    s.order = if s.large { 2 } else { 1 };
                                }
                            })
                            .on_key(move |s: &mut State, event: &KeyEvent, tx: &mut Tx| {
                                if event.key == Key::Enter {
                                    s.actions.push(format!(
                                        "enter:{id}:{}",
                                        tx.focused().unwrap_or("-")
                                    ));
                                }
                                event.key == Key::Enter
                            })
                    })),
            )
            .children((0..if s.order == 2 { 360 } else { 0 }).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let enter = || Input::Key(inuit::Key::Enter);
    let tap = |x: f32| Input::Tap(x, 20.);
    let press = |x: f32| [Input::PressDown(x, 20.), Input::PressUp(x, 20.)];
    // A key swaps the view before the click, or a release does: B swaps the
    // other two when it is pressed.
    for by in ["key", "release"] {
        // The swapped view can be drawn at once, or it is too large to be.
        for large in [false, true] {
            // The click at x=120 is a tap, or a press and a release.
            for is_tap in [true, false] {
                let mut rt = Runtime::new(
                    State {
                        order: 0,
                        large,
                        actions: Vec::new(),
                    },
                    view,
                    (400., 200.),
                    Env::default(),
                );
                rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
                    if let Key::Text(text) = &event.key
                        && text == "swap"
                    {
                        s.order = if s.large { 2 } else { 1 };
                        return true;
                    }
                    false
                });
                let frame = |rt: &mut Runtime<State>, input: &[Input]| {
                    Frames::frame(rt, 400., 200., 1., input, &mut |_| {})
                };
                // Centered in 400, A is at x=120 and B at x=200.
                frame(&mut rt, &[]).unwrap();
                let mut events = Vec::new();
                if by == "key" {
                    events.push(Input::Text("swap".into()));
                } else {
                    events.extend(press(200.));
                }
                if is_tap {
                    events.push(tap(120.));
                } else {
                    events.extend(press(120.));
                }
                events.push(enter());
                let drawn = frame(&mut rt, &events);
                // The click reaches A, the control at x=120 in the view that was
                // drawn, and the focus is A's. B is at x=120 only in the swapped
                // view. While that view cannot be drawn, the release is dropped.
                let mut want = Vec::new();
                if by == "release" {
                    want.push("press:B".to_string());
                }
                if !large {
                    want.push("press:A".to_string());
                }
                want.push("enter:A:A".to_string());
                assert_eq!(
                    rt.state.actions, want,
                    "swap by {by}, swapped view too large {large}, tap {is_tap}"
                );
                assert_eq!(drawn.is_ok(), !large);
            }
        }
    }
}

#[test]
fn a_press_waits_for_a_drawn_view_after_a_refused_first_frame() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        // 0: ABC. 1: BCA, too large to be drawn while `heavy`. 2: CAB.
        order: usize,
        heavy: bool,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        let ids = ["ABC", "BCA", "CAB"][s.order];
        col()
            .size(4000., 4000.)
            .child(row().size(240., 40.).children(ids.chars().map(|id| {
                el().key(id.to_string())
                    .size(80., 30.)
                    .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
            })))
            .children((0..if s.order == 1 && s.heavy { 360 } else { 0 }).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let new = || {
        let mut rt = Runtime::new(
            State {
                order: 0,
                heavy: false,
                actions: Vec::new(),
            },
            view,
            (240., 60.),
            Env::default(),
        );
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
            if let Key::Text(text) = &event.key {
                match text.as_str() {
                    "bad" => {
                        s.order = 1;
                        s.heavy = true;
                    }
                    "fit" => s.heavy = false,
                    "small" => s.order = 2,
                    _ => return false,
                }
                return true;
            }
            false
        });
        rt
    };
    let frame = |rt: &mut Runtime<State>, input: &[Input]| {
        Frames::frame(rt, 240., 60., 1., input, &mut |_| {})
    };
    let refused =
        |result: Result<(), String>| assert!(result.unwrap_err().contains("the arena is full"));
    // A is at x=15 in ABC, B in BCA and C in CAB.
    // The first frame cannot be drawn. The frame that first draws a view
    // takes no press, even when a key in it makes the view fit.
    let mut rt = new();
    refused(frame(&mut rt, &[Input::Text("bad".into())]));
    frame(&mut rt, &[Input::Text("fit".into()), Input::Tap(15., 15.)]).unwrap();
    assert!(
        rt.state.actions.is_empty(),
        "a press reached a control before any view was drawn: {:?}",
        rt.state.actions
    );
    frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
    assert_eq!(rt.state.actions, ["press:B"]);

    // While the view stays too large, a press hits nothing. A drag begun there
    // ends without a press once a view is drawn.
    let mut rt = new();
    refused(frame(&mut rt, &[Input::Text("bad".into())]));
    refused(frame(&mut rt, &[Input::PressDown(15., 15.)]));
    assert!(rt.state.actions.is_empty());
    frame(
        &mut rt,
        &[Input::Text("small".into()), Input::PressUp(15., 15.)],
    )
    .unwrap();
    assert!(rt.state.actions.is_empty(), "{:?}", rt.state.actions);
    frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
    assert_eq!(rt.state.actions, ["press:C"]);

    // A press begun in the frame that is refused is dropped with it. Its
    // release reaches nothing, in the frame that first draws and after one.
    for after_draw in [false, true] {
        let mut rt = new();
        refused(frame(
            &mut rt,
            &[Input::PressDown(15., 15.), Input::Text("bad".into())],
        ));
        assert!(rt.state.actions.is_empty());
        if after_draw {
            frame(&mut rt, &[Input::Text("small".into())]).unwrap();
            frame(&mut rt, &[Input::PressUp(15., 15.)]).unwrap();
        } else {
            frame(
                &mut rt,
                &[Input::Text("small".into()), Input::PressUp(15., 15.)],
            )
            .unwrap();
        }
        assert!(
            rt.state.actions.is_empty(),
            "a release reached a control before any view was drawn: {:?}",
            rt.state.actions
        );
        frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
        assert_eq!(rt.state.actions, ["press:C"]);
    }

    // A press begun on a drawn view is kept across a refused frame. Its
    // release is delivered once a newer view can be drawn.
    let mut rt = new();
    frame(&mut rt, &[]).unwrap();
    refused(frame(
        &mut rt,
        &[Input::PressDown(15., 15.), Input::Text("bad".into())],
    ));
    frame(
        &mut rt,
        &[Input::Text("small".into()), Input::PressUp(15., 15.)],
    )
    .unwrap();
    assert_eq!(rt.state.actions, ["press:A"]);

    // The first frame takes input as usual when it can be drawn.
    let mut rt = new();
    frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
    assert_eq!(rt.state.actions, ["press:A"]);
}

#[test]
fn a_press_on_a_control_the_newer_view_lacks_activates_nothing() {
    use crate::{El, col, el, row};
    use inuit_window::Frames;
    struct State {
        order: usize,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        let order = if s.order == 2 {
            "AB"
        } else {
            ["ABC", "BCA"][s.order.min(1)]
        };
        col()
            .size(4000., 4000.)
            .child(row().size(400., 40.).children(order.chars().map(|id| {
                el().key(id.to_string())
                    .size(80., 30.)
                    .focusable(true)
                    .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
            })))
            .children((0..if s.order == 1 { 360 } else { 0 }).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    let mut rt = Runtime::new(
        State {
            order: 0,
            actions: Vec::new(),
        },
        view,
        (4000., 200.),
        Env::default(),
    );
    rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
        if let Key::Text(text) = &event.key {
            s.order = if text == "fail" { 1 } else { 2 };
        }
        matches!(event.key, Key::Text(_))
    });
    let frame = |rt: &mut Runtime<State>, input: &[Input]| {
        Frames::frame(rt, 4000., 200., 1., input, &mut |_| {})
    };
    frame(&mut rt, &[]).unwrap();
    assert!(frame(&mut rt, &[Input::Text("fail".into())]).is_err());
    // C is still shown at the third position. The newer view has no C.
    frame(
        &mut rt,
        &[
            Input::Text("recover".into()),
            Input::PressDown(175., 15.),
            Input::PressUp(175., 15.),
        ],
    )
    .unwrap();
    frame(
        &mut rt,
        &[Input::Key(inuit::Key::Tab), Input::Key(inuit::Key::Enter)],
    )
    .unwrap();
    assert!(
        rt.state.actions.is_empty(),
        "a control that is gone was activated: {:?}",
        rt.state.actions
    );
    frame(&mut rt, &[Input::Tap(175., 15.)]).unwrap();
    assert!(
        rt.state.actions.is_empty(),
        "an empty position was activated"
    );
}

#[test]
fn a_press_on_an_ambiguous_control_of_the_drawn_view_is_not_carried_over() {
    use crate::{Cx, El, col, el, row};
    use inuit_window::Frames;
    struct State {
        shared_key: bool,
        swapped: bool,
        large: bool,
        actions: Vec<String>,
    }
    fn control(s: &State, first: bool) -> El {
        let id = if first { "x" } else { "y" };
        let control = el()
            .size(80., 30.)
            .focusable(true)
            .on_press(move |s: &mut State| s.actions.push(format!("press:{id}")));
        if s.shared_key {
            control.key("same")
        } else {
            control
        }
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        let (first, second) = if s.swapped {
            (false, true)
        } else {
            (true, false)
        };
        col()
            .size(4000., 4000.)
            .child(
                row()
                    .size(400., 40.)
                    .child(control(s, first))
                    .child(control(s, second)),
            )
            .children((0..if s.large { 360 } else { 0 }).map(|_| {
                row()
                    .size(4000., 12.)
                    .children((0..100).map(|_| el().size(10., 10.)))
            }))
    }
    for shared_key in [true, false] {
        let mut rt = Runtime::new(
            State {
                shared_key,
                swapped: false,
                large: false,
                actions: Vec::new(),
            },
            view,
            (4000., 200.),
            Env::default(),
        );
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, _: &mut Tx| {
            if let Key::Text(text) = &event.key {
                if text == "fail" {
                    s.large = true;
                    s.swapped = true;
                } else {
                    s.large = false;
                }
            }
            matches!(event.key, Key::Text(_))
        });
        let frame = |rt: &mut Runtime<State>, input: &[Input]| {
            Frames::frame(rt, 4000., 200., 1., input, &mut |_| {})
        };
        frame(&mut rt, &[]).unwrap();
        assert!(frame(&mut rt, &[Input::Text("fail".into())]).is_err());
        // The first position still shows x. The newer view has swapped the two controls.
        frame(
            &mut rt,
            &[
                Input::Text("recover".into()),
                Input::PressDown(15., 15.),
                Input::PressUp(15., 15.),
            ],
        )
        .unwrap();
        // Two controls with one key cannot be told apart, so that press is dropped.
        // A control without a key is known by its position, so that press stays there.
        let expected = if shared_key {
            Vec::new()
        } else {
            vec!["press:y".to_string()]
        };
        assert_eq!(
            rt.state.actions, expected,
            "before the redraw, shared key {shared_key}"
        );
        // Once the newer view is drawn, the same position is y's.
        frame(&mut rt, &[Input::Tap(15., 15.)]).unwrap();
        let mut expected = expected;
        expected.push("press:y".to_string());
        assert_eq!(
            rt.state.actions, expected,
            "after the redraw, shared key {shared_key}"
        );
    }
}
