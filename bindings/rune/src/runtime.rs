use super::{
    AppSpec, Capture, Cx, Env, FocusOrder, FocusRequest, Key, KeyEvent, KeyFocus, KeyHandler,
    KeyUpdate, Mods, OnKey, PathPart, PhantomData, Press, Tx, Value, View, json,
    motion::{Geometry, Motion, Painter, Pose, painted_edges},
};
use inuit::{Frame, Host, Input};
use inuit_core::{edit::Move, math::Rect};
use std::{collections::HashMap, fmt::Write, fs, rc::Rc};

/// The most working memory a view asks Inuit's host for. It is the scratch
/// memory of one frame's layout, not all the memory a program uses.
pub(super) const MAX_LAYOUT_ROOM: usize = 64 * 1024 * 1024;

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
    // Keep a hold's tracking data out of every queued key and click.
    Down(Box<HeldPress>),
    Release,
    Press(usize),
    Key(KeyEvent, Tx),
}

#[derive(Clone)]
struct Scroll {
    path: Rc<str>,
    bounds: Rect,
    scale: f32,
    translation: f32,
    // Rune tests movement before narrowing the offset for layout.
    offset: f64,
    max: f32,
    notch: Option<Notch>,
}

#[cfg(target_os = "linux")]
struct LinuxScroll {
    index: usize,
    lines: Option<f32>,
    continuous: bool,
}

#[cfg(target_os = "linux")]
impl LinuxScroll {
    fn points(&self, axis: f32) -> (f32, bool) {
        match self.lines {
            Some(lines) => (lines * 120., !self.continuous),
            None if self.continuous => (axis * 12., false),
            None => (axis, false),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Reveal {
    pub(super) node: u32,
    port: u32,
    top: f32,
    bottom: f32,
    max: f32,
}

impl Reveal {
    fn offset(self, current: f64) -> f64 {
        self.align(current, self.top.into(), self.bottom.into())
    }

    fn align(self, current: f64, top: f64, bottom: f64) -> f64 {
        // Stay put both when the row fits inside the viewport and when
        // the viewport fits inside a tall row (Rune scroll/edge.rs).
        if current > top && current > bottom {
            top
        } else if current < top && current < bottom {
            bottom
        } else {
            current
        }
        .clamp(0., self.max.into())
    }
}

struct WheelRun {
    x: f32,
    y: f32,
    last_frame: f64,
    window_idle: f64,
    down: bool,
    moved: bool,
}

// Native detents move the destination, not the most recently painted offset.
// Keep the continuous curve separate from Inuit's pixel-rounded layout.
#[derive(Clone, Copy)]
struct Notch {
    from: f64,
    to: f64,
    elapsed: f64,
    duration: f64,
    y1: f32,
    fresh: bool,
}

impl Notch {
    fn sample(self) -> (f64, f64) {
        if self.elapsed >= self.duration {
            return (self.to, 0.);
        }
        let (progress, slope) = ease((self.elapsed / self.duration) as f32, self.y1);
        let distance = self.to - self.from;
        (
            self.from + distance * f64::from(progress),
            distance * f64::from(slope) / self.duration,
        )
    }

    fn aim(previous: Option<Self>, scroll: &Scroll, to: f64) -> Option<Self> {
        let scale = f64::from(scroll.scale);
        if let Some(old) = previous
            && (old.to - to).abs() * scale < 0.01
        {
            return Some(Self { to, ..old });
        }
        let (from, velocity) = previous.map_or((scroll.offset, 0.), Self::sample);
        let distance = to - from;
        let pixels = distance.abs() * scale;
        if pixels < 0.01 {
            return None;
        }
        // Rune's default inverse-distance ease lasts 6–12 frames at 60 Hz.
        // A fast continuation shortens the segment. A reversal keeps the
        // incoming tangent and briefly travels in the old direction.
        let mut duration = (14. - pixels / 60.).clamp(6., 12.) / 60.;
        if velocity * distance > 0. && velocity.abs() * scale >= 0.01 {
            duration = duration.min(2.5 * (distance / velocity));
        }
        if duration < 0.01 {
            return None;
        }
        Some(Self {
            from,
            to,
            elapsed: 0.,
            duration,
            y1: 0.42 * (velocity * duration / distance).clamp(-1000., 1000.) as f32,
            fresh: previous.is_none_or(|old| old.fresh),
        })
    }
}

/// The viewport and environment a view is laid out with. The view that was
/// drawn last keeps the ones it was drawn with, so that a resize or a scale
/// change moves nothing the user still sees.
#[derive(Clone)]
struct Placement {
    viewport: (f32, f32),
    env: Env,
    scroll: Option<Scroll>,
    pose: Pose,
}

impl Placement {
    fn point(&self, x: f32, y: f32, scale: f32) -> (f32, f32) {
        let (px, py) = hit_point(x, y, scale);
        if let Some(s) = &self.scroll
            && s.bounds.contains(px, py)
        {
            // Rune tests the window clip first, then compares the point in
            // content space. At fractional scales the order matters at a seam.
            let local = y - s.translation / scale;
            let translated = hit_point(x, local, scale).1 + s.translation;
            return (
                px,
                translated.clamp(s.bounds.y, s.bounds.bottom().next_down()),
            );
        }
        (px, py)
    }

    fn read<R>(
        &self,
        host: &mut Host,
        ir: &[u8],
        use_frame: impl FnOnce(Frame<'_>) -> R,
    ) -> Result<R, String> {
        with_frame(
            host,
            ir,
            self.viewport,
            self.env,
            self.scroll.as_ref(),
            |frame| self.pose.apply(frame, Geometry::Hit, use_frame),
        )
    }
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
    Detached { old: Rc<FocusOrder>, index: usize },
}

impl Focused {
    fn source<'a>(&'a self, current: &'a FocusOrder) -> (&'a FocusOrder, usize) {
        match self {
            Self::Live(i) => (current, *i),
            Self::Detached { old, index, .. } => (old, *index),
        }
    }
}

// Only moving subtree roots need history. Keep the initial conditions, not
// frame-by-frame samples: sampling a split frame must not change retirement.
struct Presence {
    base: Segment,
    fades: Vec<Segment>,
    entering: bool,
    last_opacity: f32,
}

struct Segment {
    offset: f32,
    velocity: f32,
    elapsed: f64,
    spring: Option<f32>,
}

impl Presence {
    fn sample(&self) -> (f32, f32) {
        let (mut offset, mut velocity) = self.base.sample();
        for fade in self.fades.iter().rev() {
            let (x, v) = fade.sample();
            offset += x;
            velocity += v;
        }
        (f32::from(self.entering) + offset, velocity)
    }

    fn advance(&mut self, dt: f64) {
        self.base.elapsed += dt;
        self.fades.retain_mut(|fade| {
            fade.elapsed += dt;
            fade.elapsed < f64::from(Segment::FADE)
        });
    }

    fn retarget(previous: Option<Self>, entering: bool, reduced: bool) -> Self {
        let target = f32::from(entering);
        let mut base = Segment {
            offset: 1. - 2. * target,
            velocity: 0.,
            elapsed: 0.,
            spring: (!reduced).then_some(if entering { 0.30 } else { 0.24 }),
        };
        if let Some(mut old) = previous {
            // Rune adds tween offsets on reversal. Springs and a ninth layer
            // instead take over at the current position and velocity.
            if reduced && old.fades.len() < 7 {
                old.entering = entering;
                old.last_opacity = 1.;
                if old.base.spring.is_none() && old.base.elapsed >= f64::from(Segment::FADE) {
                    old.base = base;
                } else {
                    old.fades.push(base);
                }
                return old;
            }
            let (x, v) = old.sample();
            base.offset = x - target;
            base.velocity = v;
        }
        Self {
            base,
            fades: Vec::new(),
            entering,
            last_opacity: 1.,
        }
    }
}

impl Segment {
    const FADE: f32 = 0.18;

    fn fade(&self, t: f32) -> (f32, f32) {
        if t >= Self::FADE {
            return (0., 0.);
        }
        let inv = 1. / Self::FADE;
        let u = t * inv;
        let (y, slope) = ease(u, 0.);
        let w = 1. - u;
        (
            self.offset * (1. - y) + self.velocity * (t * w * w),
            -self.offset * slope * inv + self.velocity * (w * (1. - 3. * u)),
        )
    }
}

// Bézier (0.42, y1, 0.58, 1). Its x derivative stays positive, so
// Newton's method needs no vertical-tangent guard.
fn ease(u: f32, y1: f32) -> (f32, f32) {
    let c = 3. * 0.42;
    let b = 3. * (0.58 - 0.42) - c;
    let a = 1. - c - b;
    let dx = |s: f32| (3. * a * s + 2. * b) * s + c;
    let mut s = u;
    for _ in 0..8 {
        let err = ((a * s + b) * s + c) * s - u;
        if err.abs() < 1e-7 {
            break;
        }
        s -= err / dx(s);
    }
    let c = 3. * y1;
    let b = 3. * (1. - y1) - c;
    let a = 1. - c - b;
    (
        ((a * s + b) * s + c) * s,
        ((3. * a * s + 2. * b) * s + c) / dx(s),
    )
}

impl Segment {
    // Match the precision of Rune's six-term decay. A libm exp rounded
    // differently at a reversal can move retirement across a frame boundary.
    fn decay(x: f32) -> f32 {
        if x < -87. {
            return 0.;
        }
        let k = (x * std::f32::consts::LOG2_E).round();
        let r = (f64::from(x) - f64::from(k) * std::f64::consts::LN_2) as f32;
        let q = r * r;
        let high = 1. / 24. + r / 120. + q / 720.;
        let low = 0.5 + r / 6.;
        let scale = f32::from_bits(((127 + k as i32) as u32) << 23);
        scale * ((1. + r) + q * (low + q * high))
    }

    fn sample(&self) -> (f32, f32) {
        let t = self.elapsed as f32;
        let Some(period) = self.spring else {
            return self.fade(t);
        };
        let omega = std::f32::consts::TAU / period;
        let decay = Self::decay(-omega * t);
        if decay == 0. {
            return (0., 0.);
        }
        let a = self.offset;
        let b = self.velocity + omega * a;
        let c = b - omega * a;
        let d = -omega * b;
        let position = (a + b * t) * decay;
        let speed = (c + d * t) * decay;
        // Rune snaps a presence spring once the entire remaining tail is
        // within tolerance. A reversal can have one more extremum ahead.
        if position.abs() < 2e-5 && speed.abs() < 2e-4 {
            let tail = |a: f32, b: f32| {
                let (a, b, w) = (f64::from(a), f64::from(b), f64::from(omega));
                let at = |s: f64| ((a + b * s) * (-w * s).exp()).abs();
                let peak = if b == 0. { -1. } else { 1. / w - a / b };
                at(self.elapsed).max(if peak > self.elapsed { at(peak) } else { 0. })
            };
            let eps = 1e-5_f32;
            if tail(a, b) <= f64::from(eps) && tail(c, d) <= f64::from(10. * eps) {
                return (0., 0.);
            }
        }
        (position, speed)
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
    pub(super) fn is_named(&self, index: usize, key: &str) -> bool {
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
        self.has_path(old.path(i))
    }

    fn has_path<'a>(&self, path: impl IntoIterator<Item = &'a PathPart>) -> bool {
        let mut slots = self.slots.iter().flatten();
        let mut parent = 0;
        for part in path {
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
        measured: &mut Option<Scroll>,
    ) -> Option<(usize, bool)> {
        let scope = request.and_then(|r| r.scope.as_deref());
        let mut wanted = request.filter(|_| scope != Some(""));
        let first = frame.screen.nodes[0].children().next()?;
        let mut stack = vec![(root, first, scope.is_none(), None, None)];
        if let Some(names) = &mut self.named {
            names.resize(frame.screen.nodes.len(), false);
        }
        let mut found = None;
        let mut target = 0;
        let mut preorder = 0;
        while let Some((node, index, in_scope, mut ring, mut viewport)) = stack.pop() {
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
                if let (Some(port), Some(s)) = (viewport, measured.as_ref()) {
                    // Keep both alignments: a tall row can cover both edges.
                    self.targets[target].reveal = Some(Reveal {
                        node: index,
                        port,
                        top: s.offset as f32 + (rect.y - s.bounds.y) / s.scale,
                        bottom: s.offset as f32 + (rect.bottom() - s.bounds.bottom()) / s.scale,
                        max: s.max,
                    });
                }
                if shown && let Some(ring) = ring {
                    found.get_or_insert((target, ring));
                }
                target += 1;
                if target == self.targets.len() && self.named.is_none() {
                    break;
                }
            }
            if let Some(children) = node["children"].as_array() {
                if frame.screen.nodes[index as usize].kind == inuit_core::tree::Kind::Scroll {
                    *measured = Some(Scroll::from_frame(frame, index as usize, 0.));
                    viewport = Some(index);
                }
                let inside = in_scope || key == scope;
                let indices = frame.screen.nodes[index as usize].children();
                for (child, i) in children.iter().zip(indices).rev() {
                    stack.push((child, i, inside, ring, viewport));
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

struct HeldPress {
    capture: Capture,
    hit_button: bool,
    drawn_order: Option<Rc<FocusOrder>>,
    start: usize,
    pointer: (f32, f32),
    inside: bool,
    culled: Option<Rect>,
}

pub struct Runtime<S> {
    pub state: S,
    pub on_key: Option<OnKey<S>>,
    view: View<S>,
    cx: Cx<S>,
    viewport: (f32, f32),
    host: Host,
    motion: Motion,
    painter: Painter,
    scroll: Option<Scroll>,
    measured_scroll: Option<Scroll>,
    pending_reveal: Option<Vec<PathPart>>,
    exiting_scroll: Option<(Vec<PathPart>, Scroll)>,
    frame_clock: f64,
    wheel_run: Option<WheelRun>,
    ir: Rc<Vec<u8>>,
    dirty: bool,
    handlers: Vec<Press>,
    order: FocusOrder,
    keys: Vec<KeyHandler>,
    preview_path: Vec<usize>,
    focused: Option<Focused>,
    presence: HashMap<Vec<PathPart>, Presence>,
    focus_exits: Vec<super::FocusExit>,
    // Parent of a single batch of sibling departures, in the live order.
    exit_parent: Option<u32>,
    key_focus: Option<Box<KeyFocus>>,
    focus_visible: bool,
    activation: Option<Box<HeldActivation>>,
    centers: Vec<Center>,
    down: Option<HeldPress>,
    shift: bool,
    #[cfg(target_os = "linux")]
    commands: Vec<(usize, char)>,
    #[cfg(target_os = "linux")]
    scrolls: Vec<LinuxScroll>,
    #[cfg(target_os = "macos")]
    wheel_lines: Vec<(usize, f32)>,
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
    scroll: Option<&Scroll>,
    use_frame: impl FnOnce(Frame<'_>) -> R,
) -> Result<R, String> {
    let state;
    let context: &[u8] = if let Some(s) = scroll.filter(|s| s.offset > 0.) {
        let appearance = if env.system_dark { "dark" } else { "light" };
        state =
            json!({"inuit":{"appearance":appearance,"scroll":{(s.path.as_ref()):s.offset as f32}}})
                .to_string();
        state.as_bytes()
    } else if env.system_dark {
        br#"{"inuit":{"appearance":"dark"}}"#
    } else {
        br#"{"inuit":{"appearance":"light"}}"#
    };
    loop {
        match host.frame(ir, context, viewport.0, viewport.1, env.scale) {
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

// Rune compares half-open clip edges in points. At fractional scales the
// last point inside can round up to the excluded edge in device pixels.
fn hit_point(x: f32, y: f32, scale: f32) -> (f32, f32) {
    let pixel = |point: f32| {
        let px = point * scale;
        if px / scale > point {
            px.next_down()
        } else {
            px
        }
    };
    (pixel(x), pixel(y))
}

impl Capture {
    fn node(self, frame: &Frame<'_>, order: &FocusOrder) -> Option<usize> {
        let nodes = frame.screen.nodes;
        match self {
            Self::Button(i) => nodes.iter().position(|node| node.event.parse() == Ok(i)),
            Self::FocusOnly(i) => order.positions(i).rev().try_fold(
                inuit_core::tree::ROOT as usize,
                |parent, position| {
                    nodes[parent]
                        .children()
                        .nth(position as usize)
                        .map(|n| n as usize)
                },
            ),
        }
    }
}

// `find` reads the full box. A scripted click must land in its visible part,
// since another control can occupy the center outside a moving clip.
struct Center {
    name: Box<str>,
    full: (f32, f32),
    visible: Option<(f32, f32)>,
}

impl Scroll {
    fn from_frame(frame: &Frame<'_>, i: usize, translation: f32) -> Self {
        let laid = &frame.layout.nodes[i];
        let scale = frame.screen.scale;
        let viewport = Rect::new(0., 0., frame.layout.width, frame.layout.height);
        Self {
            path: frame.screen.nodes[i].path.into(),
            bounds: laid
                .clip
                .unwrap_or(laid.rect)
                .intersect(viewport)
                .unwrap_or(Rect::ZERO),
            scale,
            translation,
            offset: f64::from(laid.scroll / scale),
            max: laid.scroll_max / scale,
            notch: None,
        }
    }
}

fn remember(
    frame: &Frame<'_>,
    pose: &Pose,
    translation: f32,
    order: &FocusOrder,
    centers: &mut Vec<Center>,
) -> Option<Scroll> {
    let scale = frame.screen.scale;
    let viewport = Rect::new(0., 0., frame.layout.width, frame.layout.height);
    let center = |r: Rect| {
        (
            r.x / scale + (r.w / scale) * 0.5,
            r.y / scale + (r.h / scale) * 0.5,
        )
    };
    let mut next = 0;
    let mut scroll = None;
    for (i, node) in frame.screen.nodes.iter().enumerate() {
        let laid = &frame.layout.nodes[i];
        if node.kind == inuit_core::tree::Kind::Scroll {
            assert!(
                scroll.is_none(),
                "Rune supports only one scroll viewport per view"
            );
            scroll = Some(Scroll::from_frame(frame, i, translation));
        }
        // Only the view root's implicit #0 is a complete Rune path.
        if i > 1 && !order.is_named(i, node.key) {
            continue;
        }
        let full = center(pose.logical(i, laid.rect));
        let mut shown = laid.rect.intersect(viewport);
        if let Some(clip) = laid.clip {
            shown = shown.and_then(|r| r.intersect(clip));
        }
        let visible = shown.map(center);
        // Rebuild clears the names. Motion alone only changes their centers.
        if let Some(entry) = centers.get_mut(next) {
            entry.full = full;
            entry.visible = visible;
        } else {
            centers.push(Center {
                name: node.key.into(),
                full,
                visible,
            });
        }
        next += 1;
    }
    scroll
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
                system_reduced: false,
                reduced: false,
                state: PhantomData,
            },
            host: Host::from_font(font, 0).expect("cannot load Geist"),
            motion: Motion::default(),
            painter: Painter::new(font),
            scroll: None,
            measured_scroll: None,
            pending_reveal: None,
            exiting_scroll: None,
            frame_clock: 0.,
            wheel_run: None,
            ir: Rc::new(vec![]),
            dirty: true,
            handlers: vec![],
            order: FocusOrder::default(),
            keys: vec![],
            preview_path: vec![],
            focused: None,
            presence: HashMap::new(),
            focus_exits: Vec::new(),
            exit_parent: None,
            key_focus: None,
            focus_visible: false,
            activation: None,
            centers: vec![],
            down: None,
            shift: false,
            #[cfg(target_os = "linux")]
            commands: vec![],
            #[cfg(target_os = "linux")]
            scrolls: vec![],
            #[cfg(target_os = "macos")]
            wheel_lines: vec![],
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

    pub fn set_system_reduced_motion(&mut self, reduced: bool) {
        if self.cx.system_reduced != reduced {
            self.cx.system_reduced = reduced;
            self.dirty = true;
        }
    }

    pub fn system_reduced_motion(&self) -> bool {
        self.cx.system_reduced
    }

    /// The effective preference after the most recent view build.
    pub fn reduced_motion(&self) -> bool {
        self.cx.reduced
    }

    fn center(&self, key: &str) -> Option<&Center> {
        self.centers.iter().find(|entry| entry.name.as_ref() == key)
    }

    pub fn find(&self, key: &str) -> Option<(f32, f32)> {
        self.center(key).map(|entry| entry.full)
    }

    fn placement(&self) -> Placement {
        self.drawn.clone().unwrap_or(Placement {
            viewport: self.viewport,
            env: self.cx.env,
            scroll: self.scroll.clone(),
            pose: Pose::default(),
        })
    }

    fn target(&mut self, x: f32, y: f32, displayed: Option<&HitView>) -> Option<HeldPress> {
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
            Some(view) => (&view.ir, view.order.as_ref(), view.placement.clone()),
            None => (&self.ir, &self.order, self.placement()),
        };
        // The hit names the view that received it, so that the control it
        // names is found in the current view when the hit is dispatched.
        let hit_order = hit.map(|view| Rc::clone(&view.order));
        if ir.is_empty() {
            return None;
        }
        // A view that cannot be laid out has nothing to press.
        let capture = placement
            .read(&mut self.host, ir, |frame| {
                let (x, y) = placement.point(x, y, frame.screen.scale);
                // Rune clips the ink to rounded corners but hits the rectangular clip.
                let layout = &frame.layout;
                let hit = if Rect::new(0., 0., layout.width, layout.height).contains(x, y) {
                    inuit_layout::paint_order(frame.screen.nodes, true)
                        .enumerate()
                        .filter_map(|(preorder, (i, _))| {
                            // Passive ink must not hide a control in an earlier branch.
                            let node = &frame.screen.nodes[i];
                            (layout.nodes[i].contains(x, y)
                                && (node.is_pressable()
                                    || order
                                        .targets
                                        .binary_search_by_key(&(preorder as u32), |t| t.preorder)
                                        .is_ok()))
                            .then_some(i as u32)
                        })
                        .last()
                } else {
                    None
                };
                let press = hit.and_then(|hit| frame.screen.pressable(hit));
                if !order.targets.is_empty() || self.focused.is_some() {
                    let mut target = None;
                    let mut at = hit;
                    let mut reached_press = false;
                    while let Some(index) = at {
                        let node = &frame.screen.nodes[index as usize];
                        // Inuit supplies its own keys for unkeyed nodes. Match the exact
                        // sibling positions from this view, not a synthesized key.
                        target = order.targets.iter().enumerate().position(|(i, t)| {
                            // Above a press-only control, Rune only considers focusable
                            // key handlers and scroll regions (apply_press_focus).
                            if reached_press && !t.focus_from_child_press {
                                return false;
                            }
                            if let PathPart::Key(key) = &t.id
                                && key.as_ref() != node.key
                            {
                                return false;
                            }
                            let mut child = index;
                            for position in order.positions(i) {
                                let parent = frame.screen.nodes[child as usize].parent;
                                if child
                                    != frame.screen.nodes[parent as usize].first_child + position
                                {
                                    return false;
                                }
                                child = parent;
                            }
                            child == inuit_core::tree::ROOT
                        });
                        reached_press |= press == at;
                        if target.is_some() || index == inuit_core::tree::ROOT {
                            break;
                        }
                        at = Some(node.parent);
                    }
                    if target.is_some() || self.focused.is_some() {
                        self.queued.push(Pending::Focus(target, hit_order));
                    }
                    // A focusable child owns the hold even before it has a handler.
                    if !reached_press && let Some(i) = target {
                        return Some(Capture::FocusOnly(i));
                    }
                }
                let event = frame.screen.node(press?)?.event;
                event.parse().ok().map(Capture::Button)
            })
            .unwrap_or(None)?;
        Some(HeldPress {
            hit_button: matches!(capture, Capture::Button(_)),
            capture: match hit {
                Some(_) => self.order.remap_capture(order, capture)?,
                None => capture,
            },
            drawn_order: None,
            start: self.queued.len(),
            pointer: (x, y),
            inside: true,
            culled: None,
        })
    }

    /// Whether the current view can be laid out.
    fn drawable(&mut self) -> bool {
        with_frame(
            &mut self.host,
            &self.ir,
            self.viewport,
            self.cx.env,
            self.scroll.as_ref(),
            |_| (),
        )
        .is_ok()
    }

    /// Points, positive downwards for the content (opposite Inuit's offset).
    pub fn wheel(&mut self, x: f32, y: f32, dy: f32) {
        self.native_wheel(x, y, dy, false);
    }

    fn native_wheel(&mut self, x: f32, y: f32, dy: f32, notch: bool) {
        if !x.is_finite() || !y.is_finite() || !dy.is_finite() {
            return;
        }
        // Rune drops the reveal before picking a viewport, even at zero delta.
        self.pending_reveal = None;
        let Some(scroll) = &mut self.scroll else {
            return;
        };
        let base = scroll.notch.map_or(scroll.offset, |n| n.to);
        let (next, ease) = if notch && !self.cx.reduced {
            let to = (base - f64::from(dy)).clamp(0., f64::from(scroll.max));
            (scroll.offset, Notch::aim(scroll.notch, scroll, to))
        } else {
            (
                (scroll.offset - f64::from(dy)).clamp(0., f64::from(scroll.max)),
                None,
            )
        };
        let moved = ease.is_some() || next != scroll.offset;
        // Rune measures drift from the first point and idle time from the
        // last delta. A run blocked at an edge lets go on reversal.
        if let Some(run) = &mut self.wheel_run
            && self.frame_clock - run.last_frame + run.window_idle <= 0.5
            && (x - run.x).hypot(y - run.y) < 10.
            && (run.moved || run.down == (dy < 0.))
        {
            run.last_frame = self.frame_clock;
            run.window_idle = 0.;
        } else {
            let (px, py) = hit_point(x, y, scroll.scale);
            // Only a fresh pick needs room at the intended destination.
            // Rune checks the lower edge for a direct zero delta too.
            let room = if dy > 0. {
                base > 0.
            } else {
                base < f64::from(scroll.max)
            };
            if !room || !scroll.bounds.contains(px, py) {
                self.wheel_run = None;
                return;
            }
            self.wheel_run = Some(WheelRun {
                x,
                y,
                last_frame: self.frame_clock,
                window_idle: 0.,
                down: dy < 0.,
                moved,
            });
        }
        if moved
            && let Some(held) = &self.down
            && match held.capture {
                Capture::Button(i) => self.order.scroll_presses.contains(&i),
                Capture::FocusOnly(i) => self.order.scroll_focus.contains(&i),
            }
        {
            self.down = None;
        }
        scroll.notch = ease;
        scroll.offset = next;
    }

    fn navigate(&mut self, index: usize) {
        self.focused = Some(Focused::Live(index));
        // Any later navigation supersedes the request, even outside a column.
        self.pending_reveal = None;
        let Some(row) = self.order.targets[index].reveal else {
            return;
        };
        self.pending_reveal = Some(self.order.path(index).cloned().collect());
        // A key may target a returning or not-yet-drawn column. Leave the
        // displayed placement and any pointer capture alone until presentation.
        let Some(s) = self.next_scroll() else { return };
        s.notch = None;
        // Keys share the layout offset across rebuilds. Only the last
        // request follows the moving row when the frame is drawn.
        s.offset = row.offset(s.offset);
    }

    fn follow_row(&mut self, row: Reveal, dt: f64) {
        if self.motion.settle || self.cx.reduced {
            return;
        }
        let Some(s) = self.next_scroll() else {
            return;
        };
        let (offset, scale, bounds) = (s.offset, s.scale, s.bounds);
        let [dy, db] = self.motion.reveal_shift(row.node, row.port, scale, dt);
        // Measure the same pixel edges as paint. Rounding the height in
        // points instead can put a tall row on the opposite side of the clip.
        let y = bounds.y / scale;
        let viewport = bounds.h / scale;
        let size = viewport + row.bottom - row.top;
        let [start, stop] = painted_edges(y + row.top + dy, size + db - dy, size * scale, scale);
        let height = f64::from((stop - start) / scale);
        let mut current = offset;
        let q = 64. * scale;
        // Rune's follow_keeps rechecks up to three times at the same clock.
        // The spatial translation rounds independently of the content edges.
        for _ in 0..3 {
            let pan = (current * f64::from(q)).round() as f32 / q;
            let top = current + f64::from(start / scale - pan - y);
            let next = row.align(current, top, top + height - f64::from(viewport));
            if (next - current).abs() < 1. / 64. {
                break;
            }
            self.motion.reveal_pan(bounds, scale, pan);
            current = next;
        }
        if let Some(s) = self.next_scroll() {
            s.offset = current;
        }
    }

    fn next_scroll(&mut self) -> Option<&mut Scroll> {
        self.exiting_scroll
            .as_mut()
            .filter(|(path, _)| self.order.scroll_path.as_ref() == Some(path))
            .map(|(_, s)| s)
            .or(self.measured_scroll.as_mut())
            .or(self.scroll.as_mut())
    }

    fn advance_notch(&mut self, catch_up: f64, dt: f64) {
        let reduced = self.cx.reduced;
        let Some(scroll) = self.next_scroll() else {
            return;
        };
        let Some(n) = &mut scroll.notch else {
            return;
        };
        // Dispatch uses the painted offset. Only an already running curve
        // owns the earlier part of this redraw gap, even after a retarget.
        if !n.fresh {
            n.elapsed += f64::from(catch_up as f32);
        }
        if dt > 0. {
            n.fresh = false;
            n.elapsed += f64::from(dt as f32);
        }
        let max = f64::from(scroll.max);
        if reduced || n.elapsed >= n.duration {
            let scale = f64::from(scroll.scale);
            let end = (n.to * scale).round() / scale;
            scroll.offset = if (max - end) * scale < 1. { max } else { end };
            scroll.notch = None;
        } else {
            scroll.offset = n.sample().0.clamp(0., max);
        }
    }

    fn scrolled(&self) -> bool {
        self.drawn
            .as_ref()
            .and_then(|p| p.scroll.as_ref())
            .zip(self.scroll.as_ref())
            .is_some_and(|(a, b)| a.offset != b.offset)
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.pointer_down_in(x, y, None);
    }

    fn pointer_down_in(&mut self, x: f32, y: f32, displayed: Option<&HitView>) {
        // The pointer changes mode immediately, even for keys waiting in the queue.
        self.focus_visible = false;
        self.down = self.target(x, y, displayed);
    }

    fn track_press(&mut self, x: f32, y: f32) {
        let Some(held) = &self.down else {
            return;
        };
        // A moving row alone does not retrack a stationary pointer.
        if held.pointer == (x, y) {
            return;
        }
        let capture = held.capture;
        let inside = if !Rect::new(0., 0., self.viewport.0, self.viewport.1).contains(x, y) {
            false
        } else if let Some(target) = held.culled {
            target.contains(x, y)
        } else {
            let current;
            let (ir, placement, order, target) = match &self.shown {
                Some(view) => (
                    &view.ir,
                    &view.placement,
                    view.order.as_ref(),
                    view.order.remap_capture(&self.order, capture),
                ),
                None => {
                    current = self.placement();
                    (&self.ir, &current, &self.order, Some(capture))
                }
            };
            target.is_some_and(|t| {
                placement
                    .read(&mut self.host, ir, |frame| {
                        let (px, py) = placement.point(x, y, frame.screen.scale);
                        t.node(&frame, order)
                            .is_some_and(|i| frame.layout.nodes[i].contains(px, py))
                    })
                    .unwrap_or(false)
            })
        };
        if let Some(held) = &mut self.down {
            held.pointer = (x, y);
            held.inside = inside;
        }
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        self.track_press(x, y);
        if let Some(held) = self.down.take()
            && held.inside
        {
            // A rebuild can attach a handler before the next successful draw.
            // Check the displayed path at release, including after refusal.
            let displayed = match &self.shown {
                Some(view) => view.order.remap_capture(&self.order, held.capture),
                // Before the first draw, use the hit before remapping. A pending
                // measurement error already rules out drawing this batch.
                None if self.drawn.is_none() && (!held.hit_button || self.unmeasured.is_some()) => {
                    None
                }
                None => Some(held.capture),
            };
            if !matches!(displayed, Some(Capture::Button(_))) {
                return;
            }
            if held.start != self.queued.len() {
                // Release still checks the current handler and layout after keys.
                self.queued
                    .insert(held.start, Pending::Down(Box::new(held)));
                self.queued.push(Pending::Release);
            } else if let Capture::Button(index) = held.capture
                && (self.drawn.is_some() || self.drawable())
            {
                self.queued.push(Pending::Press(index));
            }
        }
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

    fn focus_ring(&self) -> Option<(u32, u32)> {
        let Some(Focused::Live(i)) = self.focused else {
            return None;
        };
        let target = &self.order.targets[i];
        if !self.focus_visible || target.collapsed || target.clips_outline {
            return None;
        }
        Some((
            target.preorder,
            self.motion.focus_color(self.cx.env.system_dark),
        ))
    }

    pub fn frame(&mut self, dt: f64) -> bool {
        // Subtract absolute frame times like Rune: (0.6 + 0.5) - 0.6 > 0.5.
        self.frame_clock += dt.max(0.);
        self.motion.headless(dt);
        let dirty = self.update() || self.scrolled();
        self.step_presence(dt.max(0.));
        if dirty
            || self.motion.running
            || self.motion.settle
            || self.focus_ring() != self.painter.focus
        {
            self.drawn(dt, |_, _| ()).expect("cannot lay out Rune view");
        } else {
            self.pending_reveal = None;
        }
        dirty || self.motion.running
    }

    fn exiting(&self, path: &[PathPart]) -> bool {
        (1..=path.len()).any(|n| self.presence.get(&path[..n]).is_some_and(|p| !p.entering))
    }

    fn step_presence(&mut self, dt: f64) {
        // Rune steps exits after dispatch, including on otherwise idle frames.
        self.presence.retain(|_, p| {
            p.advance(dt);
            let (opacity, velocity) = p.sample();
            if p.entering {
                // Rune cuts an unseen return using the preceding frame's
                // opacity, before the next window gap advances the spring.
                p.last_opacity = opacity.clamp(0., 1.);
                !p.fades.is_empty()
                    || (p.base.spring.is_none() && p.base.elapsed < f64::from(Segment::FADE))
                    || opacity != 1.
                    || velocity.abs() > f32::EPSILON
            } else {
                opacity >= 1. / 255.
            }
        });
        // A burst of passive ancestors need not leave a large table at rest.
        if self.presence.is_empty() {
            self.presence.shrink_to_fit();
        }
        self.focus_exits
            .retain(|exit| self.presence.contains_key(&exit.path));
        if self.focus_exits.is_empty() {
            self.exit_parent = None;
            self.focus_exits.shrink_to_fit();
        }
        if let Some((path, _)) = &self.exiting_scroll
            && !self.exiting(path)
            && !self.order.has_path(path)
        {
            self.exiting_scroll = None;
        }
    }

    /// Project the layout once after all input and arena retries. Only a
    /// successful draw can replace the geometry that receives pointer input.
    fn drawn<R>(
        &mut self,
        dt: f64,
        use_frame: impl FnOnce(Frame<'_>, &Pose) -> R,
    ) -> Result<R, String> {
        if let Some(error) = self.unmeasured.take() {
            return Err(error);
        }
        // A reveal follows the requested path, not the current focus. The user
        // can blur while a row moves, or restore a sibling before it lands.
        if let Some(path) = &self.pending_reveal {
            if let Some(row) = self
                .order
                .targets
                .iter()
                .enumerate()
                .find_map(|(i, t)| t.reveal.filter(|_| self.order.path(i).eq(path)))
            {
                if let Some(scroll) = self
                    .measured_scroll
                    .as_mut()
                    .or(self.scroll.as_mut().filter(|_| self.cx.reduced))
                {
                    scroll.offset = row.offset(scroll.offset);
                } else if self.shown.is_some() || self.motion.viewport_moving {
                    self.follow_row(row, dt);
                }
            } else {
                self.pending_reveal = None;
            }
        }
        let direct = self.pending_reveal.is_some() || self.scrolled();
        self.painter.focus = self.focus_ring();
        let Self {
            host,
            motion,
            painter,
            ir,
            order,
            centers,
            viewport,
            cx,
            ..
        } = self;
        let mut placement = Placement {
            viewport: *viewport,
            env: cx.env,
            scroll: None,
            pose: Pose::default(),
        };
        let scroll = self
            .exiting_scroll
            .as_ref()
            .filter(|(path, _)| order.scroll_path.as_ref() == Some(path))
            .map(|(_, scroll)| scroll)
            .or(self.measured_scroll.as_ref())
            .or(self.scroll.as_ref());
        let mut culled = None;
        let drawn = with_frame(
            host,
            ir,
            placement.viewport,
            placement.env,
            scroll,
            |frame| {
                // Layout clamping isn't input. Never carry direct speed
                // between columns or into a native wheel curve.
                if let Some(s) = scroll {
                    if s.notch.is_some()
                        || self.scroll.as_ref().is_none_or(|old| old.path != s.path)
                    {
                        motion.direct_pan(None);
                    } else if direct {
                        motion.direct_pan(Some(s.offset as f32 * s.scale));
                    }
                }
                placement.pose = motion.place(&frame, order, cx.reduced, dt, self.drawn.is_none());
                // A rebuild can retarget motion before the next drag. Keep the
                // held row's fallback bounds with the last successful draw.
                if let Some(held) = &self.down {
                    culled = held
                        .capture
                        .node(&frame, order)
                        .and_then(|i| motion.culled_target(i));
                }
                placement
                    .pose
                    .paint(frame, painter, motion.running, |frame| {
                        placement.scroll = remember(
                            &frame,
                            &placement.pose,
                            motion.translation(),
                            order,
                            centers,
                        );
                        use_frame(frame, &placement.pose)
                    })
            },
        )?;
        if drawn.is_ok() {
            if let Some(held) = &mut self.down {
                held.culled = culled;
            }
            // Only the column being drawn advances. A returning key resumes
            // its own curve, including its velocity, from the last visible step.
            if let Some(scroll) = &mut placement.scroll
                && let Some(previous) = self.next_scroll()
                && previous.path == scroll.path
            {
                let max = f64::from(scroll.max);
                scroll.offset = previous.offset.min(max);
                if let Some(n) = previous.notch {
                    scroll.notch = if n.to <= max {
                        Some(n)
                    } else if scroll.offset >= max {
                        None
                    } else {
                        Notch::aim(Some(n), scroll, max)
                    };
                }
            }
            // This view is the one a press hits from now on.
            if self.scroll.as_ref().map(|s| &s.path) != placement.scroll.as_ref().map(|s| &s.path) {
                self.wheel_run = None;
                // Only the immediately preceding viewport can ride its exit.
                // Never revive a captured press, wheel run or old callback.
                self.exiting_scroll = self
                    .shown
                    .as_ref()
                    .and_then(|view| view.order.scroll_path.as_ref())
                    .filter(|path| self.exiting(path) || self.order.has_path(*path))
                    .cloned()
                    .zip(self.scroll.take());
            }
            self.scroll = placement.scroll.clone();
            self.measured_scroll = None;
            if !self.motion.viewport_moving {
                self.pending_reveal = None;
            }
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

    fn dispatch_press(&mut self, index: usize, drawable: &mut Option<bool>) {
        if *drawable.get_or_insert_with(|| self.drawable()) {
            self.handlers[index](&mut self.state);
            self.dirty = true;
        }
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
        // A down still held at the end of the queue must also start in order.
        if let Some(held) = self.down.take() {
            if held.start == 0 {
                self.down = Some(held);
            } else {
                queue.insert(held.start, Pending::Down(Box::new(held)));
            }
        }
        // Whether a hit that named another view was dispatched.
        let mut named = false;
        // A hold can span a refused frame. Check an undrawn view once,
        // at the first release that would use one of its handlers.
        let mut drawable = self.drawn.is_some().then_some(true);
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
                            }),
                    });
                }
                Pending::Down(mut held) => {
                    held.start = 0;
                    if self.dirty {
                        // The preceding key may have restored the drawn path.
                        // Check it at the rebuild due before the next key or
                        // frame, rather than against the state before that key.
                        held.drawn_order = hit_view.clone();
                    } else if let Some(old) = &hit_view {
                        let Some(capture) = self.order.remap_capture(old, held.capture) else {
                            continue;
                        };
                        held.capture = capture;
                    }
                    self.down = Some(*held);
                }
                Pending::Release => {
                    if let Some(held) = self.down.take()
                        && let Capture::Button(index) = held.capture
                    {
                        self.dispatch_press(index, &mut drawable);
                    }
                }
                Pending::Press(index) => {
                    let index = match &hit_view {
                        Some(old) => match self.order.remap_capture(old, Capture::Button(index)) {
                            Some(Capture::Button(i)) => i,
                            _ => continue,
                        },
                        None => {
                            // pointer_up already checked this exact view.
                            drawable = Some(true);
                            index
                        }
                    };
                    self.dispatch_press(index, &mut drawable);
                }
                Pending::Key(event, mut tx) => {
                    if self.take_dirty() {
                        let previous = self.rebuild(index < last_hit);
                        drawable = None;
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
                    // A shrinking button can still be hit where it is drawn.
                    // Its path anchors Tab and names the focus for the app,
                    // but a zero-size destination cannot receive keys.
                    if let Some(Focused::Live(i)) = self.focused
                        && !self.order.targets[i].collapsed
                    {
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
                                self.navigate(j);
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
                                    self.scroll.as_ref(),
                                    |frame| self.order.tab_gap(old, *index, &frame),
                                )
                                .unwrap_or(0),
                            ),
                        };
                        if let Some(j) = tab_target(&self.order, from, gap, event.mods.shift) {
                            self.navigate(j);
                            handled = true;
                        }
                    }
                    if !handled {
                        if self
                            .on_key
                            .is_some_and(|handle| handle(&mut self.state, &event, &mut tx))
                        {
                            self.dirty |= tx.update != KeyUpdate::Live;
                        } else if tab
                            && self.focused.is_none()
                            && let Some(j) = tab_target(&self.order, None, 0, event.mods.shift)
                        {
                            self.navigate(j);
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

    fn retarget(&mut self, previous: &FocusOrder) {
        if previous.node_count == 0 || previous.slots == self.order.slots {
            return;
        }
        let mut older = std::mem::take(&mut self.focus_exits);
        let mut parents = None;
        let mut survivor = None;
        let mut siblings = previous.single_branch() && self.order.single_branch();
        for (from, other, entering) in [
            (&self.order, previous, true),
            (previous, &self.order, false),
        ] {
            let slots: HashMap<_, _> = other
                .slots
                .iter()
                .flatten()
                .map(|(at, parent, id)| ((*parent, id), *at))
                .collect();
            // Rune removes only a node whose parent stayed. Its descendants
            // ride that exit, even when a child's own entrance was unseen.
            // Follow preorder through passive parents too: they can start
            // entering before a focusable descendant has been added.
            let mut stack = Vec::new();
            let mut nodes = from.slots.iter().flatten().peekable();
            while let Some((at, parent, id)) = nodes.next() {
                while stack.last().is_some_and(|(n, _, _)| n != parent) {
                    stack.pop();
                }
                let source = stack.last().map_or(Some(0), |(_, n, _)| *n);
                let matched = source.and_then(|n| slots.get(&(n, id)).copied());
                stack.push((*at, matched, id));
                let Some(source) = source else { continue };
                if let Some(next) = matched {
                    // A pure insertion or reorder need not retire the tail.
                    if !entering && self.exit_parent == Some(*at) {
                        survivor = Some((*at, next));
                    }
                    continue;
                }
                let path: Vec<_> = stack.iter().map(|(_, _, id)| (*id).clone()).collect();
                if !entering && siblings {
                    // Compare numbers only within one order. `source` is the
                    // parent matched through the entire path in the new tree.
                    siblings = *parents.get_or_insert((*parent, source)) == (*parent, source)
                        && !(1..path.len()).any(|n| self.presence.contains_key(&path[..n]));
                }
                let old = self.presence.remove(&path).filter(|_| {
                    if !entering {
                        return true;
                    }
                    let Some(exit) = older
                        .iter()
                        .rev()
                        .take_while(|e| e.older)
                        .find(|e| e.path == path)
                    else {
                        return true;
                    };
                    // Reversing an older panel's fade for a different subtree
                    // would make its unseen new children eligible on departure.
                    let first = exit.slots[0].0;
                    siblings
                        && nodes
                            .clone()
                            .take_while(|(_, up, _)| up >= at)
                            .map(|(_, up, id)| (up - at, id))
                            .eq(exit.slots[1..].iter().map(|(_, up, id)| (up - first, id)))
                });
                // A new plain fade rides the closest early entrance. A
                // reversal instead resumes its own interrupted transition.
                let mut ancestors = (1..path.len()).filter_map(|n| self.presence.get(&path[..n]));
                if entering {
                    if old.is_none() && ancestors.next_back().is_some_and(|p| p.sample().0 < 0.5) {
                        continue;
                    }
                } else if ancestors.map(|p| p.last_opacity).product::<f32>()
                    * old.as_ref().map_or(1., |p| p.last_opacity)
                    < 1. / 512.
                {
                    continue;
                }
                if !entering {
                    // A returning path participates in keyboard rescue in its
                    // original order, after live nodes. Never retain callbacks.
                    let mut slots = vec![(other.node_count + at, source, id.clone())];
                    while let Some((child, parent, part)) =
                        nodes.next_if(|(_, parent, _)| parent >= at)
                    {
                        slots.push((
                            other.node_count + child,
                            other.node_count + parent,
                            part.clone(),
                        ));
                    }
                    self.focus_exits.push(super::FocusExit {
                        path: path.clone(),
                        slots,
                        older: false,
                    });
                }
                self.presence
                    .insert(path, Presence::retarget(old, entering, self.cx.reduced));
            }
            if entering {
                continue;
            }
            // A global tail cannot represent independent branches or a
            // departing ancestor. Extend only consecutive sibling batches
            // under one settled parent, with unambiguous slots throughout.
            let batch = parents.or(survivor).filter(|_| {
                siblings
                    && slots.len() == other.node_count as usize
                    && from
                        .slots
                        .as_ref()
                        .is_some_and(|s| s.len() == from.node_count as usize)
            });
            let prior = self.exit_parent;
            self.exit_parent = batch.map(|(_, next)| next);
            // Append older exits after the latest departures in their old
            // order. Bound metadata even under endless zero-time churn.
            let mut budget = 1024;
            let mut end = other.node_count + from.node_count;
            for mut exit in older.drain(..) {
                let Some((_, parent)) = batch.filter(|(prev, _)| Some(*prev) == prior) else {
                    break;
                };
                if self.presence.get(&exit.path).is_none_or(|p| p.entering) {
                    continue;
                }
                let cost = exit.path.len() + exit.slots.len();
                if cost > budget {
                    break;
                }
                // A positional replacement is not evidence of a returning control.
                if !exit
                    .slots
                    .iter()
                    .all(|(_, _, id)| matches!(id, PathPart::Key(k) if !k.is_empty()))
                {
                    continue;
                }
                budget -= cost;
                let first = exit.slots[0].0;
                exit.older = true;
                for (at, up, _) in &mut exit.slots {
                    *up = if *at == first {
                        parent
                    } else {
                        end + 1 + (*up - first)
                    };
                    *at = end + 1 + (*at - first);
                }
                end = exit.slots.last().unwrap().0;
                self.focus_exits.push(exit);
            }
            let exits: std::collections::HashSet<_> =
                self.focus_exits.iter().map(|exit| &exit.path).collect();
            // Multiple key handlers may rebuild before the next draw. Keep
            // both the displayed and the preceding column's exits until then.
            let displayed = self
                .shown
                .as_ref()
                .and_then(|v| v.order.scroll_path.as_ref());
            let preceding = self.exiting_scroll.as_ref().map(|(path, _)| path);
            self.presence.retain(|path, p| {
                if p.entering {
                    path.iter()
                        .try_fold(0, |parent, id| slots.get(&(parent, id)).copied())
                        .is_some()
                } else {
                    exits.contains(path)
                        || [displayed, preceding]
                            .into_iter()
                            .flatten()
                            .any(|s| s.starts_with(path))
                }
            });
        }
    }

    fn rebuild(&mut self, pending_hit: bool) -> Rc<FocusOrder> {
        let focus_to = self.key_focus.as_mut().and_then(|f| f.request.take());
        self.painter.rebuild();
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
        self.cx.reduced = self.cx.system_reduced;
        let mut view = (self.view)(&self.state, &mut self.cx);
        let mut counts = Default::default();
        view.resolve_focus_keys(&mut Default::default(), &mut counts);
        // A queued hit can name a disabled path even if the entire view is passive.
        if counts.targets != 0
            || pending_hit
            || counts.keyed_scroll
            || previous.scroll_path.is_some()
            || self.exiting_scroll.is_some()
        {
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
        self.down = self.down.take().and_then(|mut held| {
            let source = held.drawn_order.take();
            held.capture = self
                .order
                .remap_capture(source.as_deref().unwrap_or(&previous), held.capture)?;
            Some(held)
        });
        self.ir = Rc::new(json!({"version":7, "root":[root]}).to_string().into_bytes());
        let pending = self.measured_scroll.take();
        let measured = if (self.order.has_unnamed && self.order.named.is_some())
            || self.order.measure_targets
            || ((counts.scroll_targets || focus_to.is_some()) && !self.order.targets.is_empty())
        {
            with_frame(
                &mut self.host,
                &self.ir,
                self.viewport,
                self.cx.env,
                pending.as_ref().or(self.scroll.as_ref()),
                |frame| {
                    let focus = self.order.measure(
                        &root,
                        &frame,
                        focus_to.as_ref(),
                        &mut self.measured_scroll,
                    );
                    if let (Some(live), Some(next)) = (&self.scroll, &self.measured_scroll)
                        && live.path == next.path
                    {
                        // A live column already owns its navigation offset.
                        // Commit the layout before routing the next key.
                        self.measured_scroll = None;
                        self.motion
                            .retarget(&frame, &self.order, self.cx.reduced, true);
                    }
                    focus
                },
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
                let exiting =
                    matches!(f, Focused::Detached { .. }) && !previous.contains_path(source, i);
                if exiting && !self.order.contains_path(source, i) {
                    let path = source.path(i).cloned().collect::<Vec<_>>();
                    if !self.exiting(&path) {
                        return None;
                    }
                }
                let exits = if self.focus_visible && matches!(f, Focused::Live(_)) {
                    &self.focus_exits[..]
                } else {
                    &[]
                };
                self.order
                    .restore(source, i, exiting.then_some(&previous), exits)
                    .map(Focused::Live)
            });
        }
        self.retarget(&previous);
        previous
    }

    fn visible_center(&self, key: &str) -> Result<(f32, f32), String> {
        self.center(key)
            .ok_or_else(|| format!("no Rune element named {key}"))?
            .visible
            .ok_or_else(|| format!("Rune element {key} has no visible area"))
    }

    pub fn click(&mut self, key: &str) {
        self.motion.settle = true;
        self.frame(1. / 60.);
        let (x, y) = self
            .visible_center(key)
            .unwrap_or_else(|error| panic!("{error}"));
        self.pointer_down(x, y);
        self.pointer_up(x, y);
        self.frame(1. / 60.);
    }
}

#[cfg(target_os = "linux")]
impl<S: 'static> inuit_window::LinuxFrames for Runtime<S> {
    fn x11_event_driven(&self) -> bool {
        true
    }

    fn linux_scroll_metadata(&self) -> bool {
        true
    }

    fn linux_scroll(&mut self, index: usize, lines: Option<f32>, continuous: bool) {
        self.scrolls.push(LinuxScroll {
            index,
            lines,
            continuous,
        });
    }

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
    fn macos_wheel_metadata(&self) -> bool {
        true
    }

    #[cfg(target_os = "macos")]
    fn macos_wheel_lines(&mut self, lines: Vec<(usize, f32)>) {
        self.wheel_lines = lines;
    }

    #[cfg(target_os = "macos")]
    fn handles_escape(&self) -> bool {
        self.on_key.is_some()
            || self
                .keys
                .iter()
                .any(|key| key.preview.is_some() || key.handle.is_some())
    }

    fn needs_frame(&self) -> bool {
        self.scroll.as_ref().is_some_and(|s| s.notch.is_some())
            || self.motion.running
            || !self.presence.is_empty()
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
        let (catch_up, dt, elapsed) = self.motion.begin_window();
        if let Some(run) = &mut self.wheel_run {
            run.window_idle += elapsed;
        }
        // Retarget at the caught-up time, but keep exiting paths available
        // to this input batch until the post-dispatch step.
        for p in self.presence.values_mut() {
            p.advance(catch_up);
        }
        if self.viewport != (width, height) || self.cx.env.scale != scale {
            self.viewport = (width, height);
            self.cx.env.scale = scale;
            self.motion.settle = true;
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
        #[cfg(target_os = "macos")]
        let mut lines = std::mem::take(&mut self.wheel_lines).into_iter().peekable();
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
                Input::Scroll { x, y, dy, .. } => {
                    // AppKit reports the wheel's position even when neither axis moves.
                    #[cfg(target_os = "macos")]
                    self.track_press(x / scale, y / scale);
                    #[cfg(target_os = "linux")]
                    let (dy, notch) = self
                        .scrolls
                        .binary_search_by_key(&index, |event| event.index)
                        .map_or((dy, false), |i| self.scrolls[i].points(dy));
                    // Rune treats even a fractional AppKit line as a notch.
                    #[cfg(target_os = "macos")]
                    let (dy, notch) = lines
                        .next_if(|&(i, _)| i == index)
                        .map_or((dy, false), |(_, count)| (count * 40., true));
                    #[cfg(not(any(target_os = "linux", target_os = "macos")))]
                    let notch = false;
                    // A horizontal host event is not a direct vertical wheel call.
                    if dy == 0. {
                        self.pending_reveal = None;
                        continue;
                    }
                    self.native_wheel(x / scale, y / scale, -dy, notch);
                    continue;
                }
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
                Input::Drag(x, y) => {
                    self.track_press(x / scale, y / scale);
                    continue;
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
                            placement: self.placement(),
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
        {
            self.commands.clear();
            self.scrolls.clear();
        }
        self.step_presence(dt);
        let mut present = |frame: Frame<'_>| {
            draw(inuit_gpu::Source {
                records: frame.records,
                masks: &frame.pages,
                pictures: &frame.images,
                marks: &frame.marks,
            })
        };
        self.advance_notch(catch_up, dt);
        // Window damage can request the last settled draw again. A rebuild
        // takes `drawn` and invalidates the matching records together.
        let drawn = if self.drawn.is_some()
            && !self.scrolled()
            && self.focus_ring() == self.painter.focus
            && !self.motion.running
            && !self.motion.settle
            && !self.refused
        {
            self.pending_reveal = None;
            with_frame(
                &mut self.host,
                &self.ir,
                self.viewport,
                self.cx.env,
                self.scroll.as_ref(),
                |frame| present(self.painter.replay(frame)),
            )
        } else {
            self.drawn(dt, |frame, _| present(frame))
        };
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
        let steps: Vec<Value> = serde_json::from_slice(
            &fs::read(path).expect("cannot read script"),
        )
        .unwrap_or_else(|error| {
            eprintln!("rune: invalid script: {error}");
            std::process::exit(2);
        });
        replay(&mut rt, &steps);
    }
    // A script describes the end state, not a timed capture of its last step.
    rt.motion.settle = true;
    rt.drawn(0., |frame, pose| {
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
            pose.apply(frame, Geometry::Logical, |frame| {
                fs::write(path, inuit::tree_json(&frame).to_string()).expect("cannot write tree");
            });
        }
    })
    .expect("cannot draw Rune view");
}

fn replay<S: 'static>(rt: &mut Runtime<S>, steps: &[Value]) {
    const DT: f64 = 1. / 60.;
    let timed = steps.iter().any(|step| step["type"] == "wheel");
    let seconds = |step: &Value, field: &str, default| {
        let t = step[field].as_f64().unwrap_or(default);
        if !(0.0..=86_400.).contains(&t) {
            eprintln!("rune: script \"{field}\" must be between 0 and 86400 seconds: {t}");
            std::process::exit(2);
        }
        t
    };
    let mut events = Vec::with_capacity(steps.len());
    for step in steps {
        let t = if timed { seconds(step, "t", 0.) } else { 0. };
        events.push((t, Some(step)));
        if timed && matches!(step["type"].as_str(), Some("tap" | "click")) {
            // As in Rune, a synthetic up is relative to the last down, not
            // a second lookup of a key that may have scrolled out of view.
            let hold = seconds(step, "hold", 0.08);
            events.push((t + hold, None));
        }
    }
    if timed {
        events.sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    // The headless host feeds every event due by k/60 + 1 ns before drawing
    // tick k. Scripts without wheels keep their settled, file-order steps.
    let tick = |at: f64| {
        let k = (at / DT) as u64;
        k.saturating_add(u64::from(at > k as f64 * DT + 1e-9))
    };
    let mut next = 1;
    let mut down = (0., 0.);
    for batch in events.chunk_by(|a, b| timed && tick(a.0) == tick(b.0)) {
        let frame = if timed { tick(batch[0].0) } else { 0 };
        // Rune's vertical latch reads the virtual clock before the frame.
        // Tick zero has no duration. Even skipped draws must add DT one at
        // a time: rounding changes which side of the 0.5 s cutoff we land on.
        for _ in next..frame {
            if inuit_window::Frames::needs_frame(rt) {
                rt.frame(DT);
            } else {
                rt.frame_clock += DT;
            }
        }
        for &(_, step) in batch {
            let Some(step) = step else {
                rt.pointer_up(down.0, down.1);
                continue;
            };
            let point = |field: &str| {
                step[field]
                    .as_f64()
                    .unwrap_or_else(|| panic!("expected {field}")) as f32
            };
            match step["type"].as_str() {
                Some(action @ ("wheel" | "down" | "up" | "tap" | "click")) => {
                    if !timed {
                        rt.motion.settle = true;
                        rt.frame(0.);
                    }
                    let (x, y) = match step["key"].as_str() {
                        Some(key) => rt.visible_center(key).unwrap_or_else(|error| {
                            eprintln!("rune: cannot {action}: {error}");
                            std::process::exit(2);
                        }),
                        None => (point("x"), point("y")),
                    };
                    match action {
                        "wheel" => {
                            // A positioned Rune script gesture first moves the
                            // pointer, even when neither axis scrolls.
                            rt.track_press(x, y);
                            let dy = point("dy");
                            if dy != 0. {
                                rt.wheel(x, y, dy);
                            }
                        }
                        "up" => rt.pointer_up(x, y),
                        _ => {
                            down = (x, y);
                            rt.pointer_down(x, y);
                            if !timed && action != "down" {
                                rt.pointer_up(x, y);
                            }
                        }
                    }
                }
                Some("key") => {
                    let mods = script_mods(step);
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
                }
                _ => panic!("unsupported Rune script action: {}", step["type"]),
            }
        }
        rt.frame(if frame == 0 { 0. } else { DT });
        next = frame + 1;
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
        &rt.drawn(0., |frame, _| inuit::software(&frame)).unwrap()[center..center + 3],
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
        &rt.drawn(0., |frame, _| inuit::software(&frame)).unwrap()[center..center + 3],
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
#[should_panic(expected = "only one scroll viewport per view")]
fn sibling_scroll_viewports_are_rejected() {
    Runtime::new(
        (),
        |_, _| {
            crate::col().children(["a", "b"].map(|key| {
                crate::col()
                    .key(key)
                    .size(80., 40.)
                    .scroll(crate::ScrollSpec::default())
            }))
        },
        (80., 80.),
        Env::default(),
    )
    .frame(0.);
}

#[test]
#[should_panic(expected = "only one scroll viewport per view")]
fn nested_scroll_viewports_are_rejected() {
    Runtime::new(
        (),
        |_, _| {
            crate::col()
                .size(80., 80.)
                .scroll(crate::ScrollSpec::default())
                .child(
                    crate::col()
                        .size(80., 40.)
                        .scroll(crate::ScrollSpec::default()),
                )
        },
        (80., 80.),
        Env::default(),
    )
    .frame(0.);
}

#[test]
fn keyboard_ring_paints_outside_the_row_until_pointer_down() {
    let mut rt = Runtime::new(
        "",
        |_, _| {
            let [a, b, c] = ["a", "b", "c"].map(|key| {
                crate::row()
                    .key(key)
                    .size(80., 20.)
                    .focusable(true)
                    .on_press(move |hit: &mut &'static str| *hit = key)
                    .fill(crate::Color::srgb_u8(120, 130, 117))
            });
            crate::col().size(80., 60.).children([
                crate::col().child(a),
                crate::col().children([b, c.clip_rounded(0.)]),
            ])
        },
        (80., 60.),
        Env::new(false, 2.),
    );
    rt.on_key = Some(|_, event, tx| {
        if event.key != Key::Escape {
            return false;
        }
        tx.blur();
        true
    });
    let pixels =
        |rt: &mut Runtime<&'static str>| rt.drawn(0., |frame, _| inuit::software(&frame)).unwrap();
    rt.frame(0.);
    let plain = pixels(&mut rt);
    rt.key(Key::Tab.into());
    rt.key(Key::Tab.into());
    rt.frame(0.);
    let focused = pixels(&mut rt);
    // The following row covers the lower edge. The upper edge is six pixels tall.
    for (y, (a, b)) in plain
        .as_chunks::<640>()
        .0
        .iter()
        .zip(focused.as_chunks::<640>().0)
        .enumerate()
    {
        assert_eq!(a != b, (34..40).contains(&y), "row {y}");
    }
    rt.key(Key::Tab.into());
    rt.frame(0.);
    // The target's own clip hides its exterior outline.
    assert_eq!(pixels(&mut rt), plain);
    rt.key(Key::Escape.into());
    rt.frame(0.);
    assert_eq!(pixels(&mut rt), plain);
    rt.key(Key::Tab.into());
    rt.key(Key::Tab.into());
    rt.frame(0.);
    assert_eq!(pixels(&mut rt), focused);
    // The band above b still belongs to a for hit testing.
    rt.pointer_down(20., 19.);
    rt.frame(0.);
    assert_eq!(pixels(&mut rt), plain);
    rt.pointer_up(20., 19.);
    rt.frame(0.);
    assert_eq!(rt.state, "a");
}

#[test]
fn later_branch_covers_overflow_for_paint_and_press_with_or_without_focus() {
    for (height, tab) in [(60., false), (60., true), (120., false), (120., true)] {
        let mut rt = Runtime::new(
            (height, ""),
            |&(height, _), _| {
                let target = |key, height, red| {
                    crate::row()
                        .key(key)
                        .size(80., height)
                        .focusable(true)
                        .fill(crate::Color::srgb_u8(red, 0, 0))
                        .on_press(move |hit: &mut (f32, &'static str)| hit.1 = key)
                };
                crate::col().size(80., 100.).children([
                    target("header", 20., 0),
                    crate::row()
                        .size(80., 40.)
                        .center()
                        .child(target("early", height, 50)),
                    // At 120 the earlier child covers the entire later fill in storage order.
                    target("late", 40., 200),
                ])
            },
            (80., 100.),
            Env::default(),
        );
        rt.frame(0.);
        if tab {
            rt.key(Key::Tab.into());
            rt.frame(0.);
        }
        let pixels = rt.drawn(0., |frame, _| inuit::software(&frame)).unwrap();
        for (y, red, key) in [(60, 200, "late"), (59, 50, "early"), (69, 200, "late")] {
            assert_eq!(pixels[(y * 80 + 40) * 4 + 2], red);
            rt.pointer_down(40., y as f32);
            rt.frame(0.);
            rt.pointer_up(40., y as f32);
            rt.frame(0.);
            assert_eq!(rt.state.1, key);
        }
    }
}

#[test]
fn passive_siblings_let_overflow_receive_presses_until_a_focus_target_blocks_it() {
    for (focusable, expected) in [(false, "early"), (true, "")] {
        let mut rt = Runtime::new(
            (focusable, ""),
            |&(focusable, _), _| {
                crate::col()
                    .size(80., 80.)
                    .on_press(|s: &mut (bool, &'static str)| s.1 = "root")
                    .children([
                        crate::row().size(80., 40.).center().child(
                            crate::row()
                                .size(80., 60.)
                                .on_press(|s: &mut (bool, &'static str)| s.1 = "early"),
                        ),
                        crate::row().size(80., 40.).child(
                            crate::row()
                                .key("later")
                                .size(80., 40.)
                                .focusable(focusable),
                        ),
                    ])
            },
            (80., 80.),
            Env::default(),
        );
        rt.frame(0.);
        rt.pointer_down(40., 44.);
        rt.frame(0.);
        rt.pointer_up(40., 44.);
        rt.frame(0.);
        assert_eq!(rt.state.1, expected);
    }
}

#[test]
fn keyboard_reveal_leaves_a_tall_row_covering_the_viewport() {
    for (start, expected) in [
        (0., 168.),
        (96., 96.),
        (130., 130.),
        (168., 168.),
        (220., 96.),
    ] {
        let mut rt = Runtime::new(
            (),
            |_, _| {
                crate::col()
                    .size(80., 120.)
                    .scroll(crate::ScrollSpec::default())
                    .children([
                        crate::row().size(80., 96.),
                        crate::row().key("card").size(80., 192.).focusable(true),
                        crate::row().size(80., 100.),
                    ])
            },
            (80., 120.),
            Env::new(false, 1.),
        );
        rt.frame(0.);
        rt.wheel(10., 10., -start);
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.frame(0.);
        assert_eq!(
            rt.find("card"),
            Some((40., 192. - expected)),
            "from {start}"
        );
    }
}

#[test]
fn wheel_interrupts_the_painted_tall_row_alignment() {
    // The last two cases straddle different alignments at the same scale.
    for (scale, height, banner, age, frames, tap, hit) in [
        (1.25, 160., 80., 2. / 60., 2, 50., false),
        (1.5, 184., 160., 0.03, 4, 50., true),
        (1.75, 140., 160., 0.08, 4, 35., true),
        (1.75, 140., 160., 0.12, 4, 24., true),
    ] {
        let mut rt = Runtime::new(
            (false, false, height, banner),
            |s: &(bool, bool, f32, f32), _| {
                crate::col()
                    .size(96., 120.)
                    .scroll(crate::ScrollSpec::default())
                    .child(
                        crate::col().w_full().children([
                            crate::row().w_full().h(if s.0 { 8. + s.3 } else { 8. }),
                            crate::row()
                                .key("card")
                                .w_full()
                                .h(s.2)
                                .focusable(true)
                                .on_press(|s: &mut (bool, bool, f32, f32)| s.1 = true),
                        ]),
                    )
            },
            (96., 120.),
            Env::new(false, scale),
        );
        rt.on_key = Some(|s, event, _| {
            s.0 = true;
            event.key != Key::Tab
        });
        rt.frame(0.);
        rt.key(Key::Text("i".into()).into());
        rt.frame(age);
        rt.key(Key::Tab.into());
        for _ in 0..frames {
            rt.frame(1. / 60.);
        }
        rt.wheel(48., 40., 20.);
        rt.frame(1.);
        rt.pointer_down(48., tap);
        rt.pointer_up(48., tap);
        rt.frame(0.);
        assert_eq!(rt.state.1, hit, "scale {scale}, age {age}");
    }
}

#[test]
fn keyboard_reveal_follows_the_moving_row_after_removal() {
    enum Step {
        Forward,
        Reverse,
        Restore,
        RestoreAndReverse,
        RestoreThenReverse,
        Wheel(f32, f32),
    }
    use Step::*;
    for (reduced, age, step, offset, hit) in [
        (false, 1. / 60., Forward, 52.28125, 2),
        (true, 1. / 60., Forward, 32., 1),
        (false, 1., Forward, 32., 1),
        (false, 1. / 60., Reverse, 32., 1),
        (false, 1. / 60., Restore, 56., 3),
        (true, 1. / 60., Restore, 32., 2),
        (false, 1. / 60., RestoreAndReverse, 32., 3),
        (false, 1., RestoreThenReverse, 33.15625, 4),
        (false, 1. / 60., Wheel(10., 0.), 52.28125, 2),
        (false, 1. / 60., Wheel(-1., -1.), 52.28125, 2),
    ] {
        let mut rt = Runtime::new(
            (false, None),
            |state: &(bool, Option<usize>), _| {
                let rows = [24., 32., 32., 24., 20., 36., 52., 28.]
                    .into_iter()
                    .enumerate()
                    .filter(|(i, _)| *i != 3 || !state.0)
                    .map(|(i, h)| {
                        crate::row()
                            .key(i.to_string())
                            .size(80., h)
                            .focusable(true)
                            .on_press(move |state: &mut (bool, Option<usize>)| state.1 = Some(i))
                    });
                crate::col()
                    .size(80., 120.)
                    .scroll(crate::ScrollSpec::default())
                    .child(
                        crate::col()
                            .child(crate::row().size(80., 8.))
                            .children(rows),
                    )
            },
            (80., 120.),
            Env::new(false, 1.),
        );
        rt.on_key = Some(|state, event, _| {
            let Key::Text(key) = &event.key else {
                return false;
            };
            state.0 = key == "d";
            true
        });
        rt.set_system_reduced_motion(reduced);
        rt.frame(0.);
        for _ in 0..4 {
            rt.key(Key::Tab.into());
        }
        rt.frame(1. / 60.);
        rt.key(Key::Text("d".into()).into());
        rt.frame(age);
        rt.key(Key::Tab.into());
        if matches!(step, RestoreAndReverse | RestoreThenReverse) {
            rt.key(Key::Text("r".into()).into());
            if matches!(step, RestoreThenReverse) {
                rt.frame(1. / 60.);
            }
        }
        if matches!(step, Reverse | RestoreAndReverse | RestoreThenReverse) {
            rt.key(KeyEvent {
                key: Key::Tab,
                mods: Mods::SHIFT,
            });
        }
        rt.frame(1. / 60.);
        if let Wheel(y, dy) = step {
            rt.wheel(10., y, dy);
        }
        if matches!(step, Restore | Wheel(..)) {
            rt.key(Key::Text("r".into()).into());
            rt.frame(1. / 60.);
        }
        if !matches!(step, Forward | Reverse) {
            rt.frame(1.);
        }
        assert_eq!(rt.find("0"), Some((40., 20. - offset)));
        let y = match step {
            RestoreAndReverse => 72.,
            RestoreThenReverse => 87.,
            Restore | Wheel(..) => 42.,
            _ => 16.,
        };
        rt.pointer_down(10., y);
        rt.pointer_up(10., y);
        rt.frame(0.);
        assert_eq!(rt.state.1, Some(hit));
    }
}

#[test]
fn keyboard_reveal_tracks_each_stop_and_preserves_the_displayed_press() {
    use inuit_window::Frames;
    for reduced in [false, true] {
        let mut rt = Runtime::new(
            Vec::new(),
            |_: &Vec<usize>, _| {
                crate::col()
                    .w_full()
                    .h_full()
                    .scroll(crate::ScrollSpec::default())
                    .child(crate::col().w_full().children((0..8).map(|i| {
                        crate::row()
                            .key(i.to_string())
                            .size(80., 20.)
                            .focusable(true)
                            .on_press(move |hits: &mut Vec<usize>| hits.push(i))
                    })))
            },
            (80., 60.),
            Env::new(false, 1.25),
        );
        rt.set_system_reduced_motion(reduced);
        rt.frame(0.);
        rt.wheel(10., 10., -50.);
        rt.frame(0.);
        rt.key(Key::Tab.into());
        rt.repeat_key(Key::Tab.into());
        rt.pointer_down(10., 15.);
        rt.frame(0.);
        // The first stop pulled the list to zero before the second was chosen.
        assert_eq!(rt.find("0"), Some((40., 10.)));
        rt.pointer_up(10., 15.);
        rt.frame(0.);
        assert_eq!(rt.state, [3]);
        rt.pointer_down(10., 15.);
        rt.pointer_up(10., 15.);
        rt.frame(0.);
        assert_eq!(rt.state, [3, 0]);

        // Wrap to the last row, pass a visible row, then reveal the half
        // row clipped by the resized viewport's top edge.
        let back = [Input::Key(inuit::Key::BackTab)];
        Frames::frame(&mut rt, 80., 50., 1.25, &back, &mut |_| {}).unwrap();
        assert_eq!(rt.find("7"), Some((40., 40.)));
        Frames::frame(&mut rt, 80., 50., 1.25, &back, &mut |_| {}).unwrap();
        assert_eq!(rt.find("7"), Some((40., 40.)));
        Frames::frame(&mut rt, 80., 50., 1.25, &back, &mut |_| {}).unwrap();
        assert_eq!(rt.find("5"), Some((40., 10.)));
    }
}

#[test]
fn a_pending_reveal_survives_rebuilds_only_until_the_next_draw() {
    for (seen, steps, replace, draw_between, last_y) in [
        (false, 1, false, false, 30.),
        (false, 1, false, true, 110.),
        (false, 2, false, false, 50.),
        (false, 1, true, false, 110.),
        (true, 1, true, false, 30.),
    ] {
        let mut rt = Runtime::new(
            "a",
            |page, _| {
                crate::col()
                    .key(*page)
                    .size(80., 40.)
                    .scroll(crate::ScrollSpec::default())
                    .children((0..6).map(|i| {
                        crate::row()
                            .key(i.to_string())
                            .size(80., 20.)
                            .focusable(true)
                    }))
            },
            (80., 40.),
            Env::default(),
        );
        rt.on_key = Some(|page, event, tx| {
            match event.key {
                Key::Home => *page = "a",
                Key::End => *page = "b",
                Key::Escape => tx.blur(),
                _ => return false,
            }
            true
        });
        rt.frame(0.);
        if seen {
            rt.key(Key::End.into());
            rt.frame(1. / 60.);
            rt.key(Key::Home.into());
            rt.frame(1. / 60.);
        }
        rt.key(Key::End.into());
        for _ in 0..steps {
            rt.key(KeyEvent {
                key: Key::Tab,
                mods: Mods::SHIFT,
            });
        }
        rt.key(Key::Escape.into());
        rt.key(Key::Home.into());
        if replace {
            rt.key(Key::Tab.into());
            rt.key(Key::Escape.into());
        }
        if draw_between {
            rt.frame(0.);
        }
        rt.key(Key::End.into());
        rt.frame(0.);
        assert_eq!(
            rt.find("5"),
            Some((40., last_y)),
            "seen={seen}, steps={steps}, replace={replace}, draw={draw_between}"
        );
    }
}

#[test]
fn keyboard_reveal_stays_with_the_column_that_received_navigation() {
    let mut rt = Runtime::new(
        (),
        |_, cx| {
            crate::col()
                .key(if cx.system_dark() { "night" } else { "day" })
                .size(80., 50.)
                .scroll(crate::ScrollSpec::default())
                .child(crate::col().focus_group().children((0..5).map(|i| {
                    crate::row()
                        .key(i.to_string())
                        .size(80., 20.)
                        .focusable(true)
                })))
        },
        (80., 50.),
        Env::new(false, 1.),
    );
    rt.frame(0.);
    rt.wheel(10., 10., -15.);
    rt.frame(0.);
    rt.set_system_dark(true);
    rt.key(Key::Tab.into());
    rt.key(Key::End.into());
    rt.frame(0.016);
    assert_eq!(rt.find("4"), Some((40., 40.)));
    rt.set_system_dark(false);
    rt.frame(0.);
    assert_eq!(rt.find("0"), Some((40., -5.)));

    // The detent pauses while the other column is drawn. A reveal on
    // return must also cancel the remaining travel, even on a visible row.
    rt.native_wheel(10., 10., -120., true);
    rt.advance_notch(0., 0.05);
    rt.frame(0.05);
    rt.set_system_dark(true);
    rt.frame(0.016);
    rt.advance_notch(0.2, 0.01);
    rt.set_system_dark(false);
    rt.frame(0.016);
    rt.advance_notch(0., 0.05);
    rt.frame(0.05);
    assert!((rt.find("0").unwrap().1 + 22.5).abs() < 0.01);
    rt.key(Key::Tab.into());
    rt.key(Key::Home.into());
    rt.frame(0.);
    rt.advance_notch(0.2, 0.01);
    rt.frame(0.01);
    assert_eq!(rt.find("0"), Some((40., 10.)));
}

#[test]
fn wheel_reveals_inserted_layout_without_an_unseen_row_sliding_through() {
    let mut rt = Runtime::new(
        (false, None),
        |state: &(bool, Option<i32>), _| {
            crate::col()
                .size(80., 40.)
                .scroll(crate::ScrollSpec::default())
                .children((if state.0 { -1 } else { 0 }..10).map(|id| {
                    crate::row()
                        .key(id.to_string())
                        .size(80., 20.)
                        .on_press(move |s: &mut (bool, Option<i32>)| s.1 = Some(id))
                }))
        },
        (80., 40.),
        Env::new(false, 1.),
    );
    rt.on_key = Some(|state, _, _| {
        state.0 = true;
        true
    });
    rt.frame(0.);
    rt.key(Key::Home.into());
    rt.frame(1. / 60.);
    // Neighbours just outside the viewport still animate. Far rows land.
    assert!(rt.find("2").unwrap().1 < 55.);
    assert_eq!(rt.find("5").unwrap().1, 130.);
    rt.wheel(10., 10., -100.);
    rt.frame(1. / 60.);
    rt.pointer_down(10., 10.);
    rt.pointer_up(10., 10.);
    rt.frame(0.);
    assert_eq!(rt.state.1, Some(4));
    // The tap rebuilt the view during the insertion. Row 2 was beyond
    // the retained band and landed. Row 3 kept moving and covers it.
    rt.wheel(10., 10., 40.);
    rt.frame(1. / 60.);
    assert_eq!(rt.find("2").unwrap().1, 10.);
    assert_eq!(rt.find("3").unwrap().1, 15.625);
    rt.pointer_down(10., 10.);
    rt.pointer_up(10., 10.);
    rt.frame(0.);
    assert_eq!(rt.state.1, Some(3));
}

#[test]
fn a_returning_focus_ring_can_reach_the_clip_before_its_row() {
    for (gap, landed) in [(3., false), (4., true)] {
        let mut rt = Runtime::new(
            (120. + gap, false),
            |&(height, expanded), _| {
                crate::col()
                    .size(96., 120.)
                    .scroll(crate::ScrollSpec::default())
                    .child(crate::row().h(if expanded { height + 200. } else { height }))
                    .child(crate::row().key("tail").size(96., 24.).focusable(true))
            },
            (96., 120.),
            Env::new(false, 2.),
        );
        rt.on_key = Some(|s, _, _| {
            s.1 = !s.1;
            true
        });
        rt.frame(0.);
        rt.key(Key::Home.into());
        rt.frame(0.06);
        rt.key(Key::Home.into());
        rt.frame(1. / 60.);
        rt.wheel(48., 40., -40.);
        rt.frame(1. / 60.);
        assert_eq!(rt.find("tail").unwrap().1 == 108., landed);
    }
}

#[test]
fn only_the_first_rebuild_before_draw_can_cut_a_hidden_track() {
    for (rebuild_first, last, expected) in [
        (true, Key::Home, 108.),
        (false, Key::Home, 86.34375),
        (true, Key::End, 184.125),
        (false, Key::End, 162.46875),
    ] {
        let mut rt = Runtime::new(
            136.,
            |&height, _| {
                crate::col()
                    .size(96., 120.)
                    .scroll(crate::ScrollSpec::default())
                    .child(crate::row().h(height))
                    .child(crate::row().key("tail").size(96., 24.).focusable(true))
            },
            (96., 120.),
            Env::new(false, 1.),
        );
        rt.on_key = Some(|height, event, _| {
            *height = match event.key {
                Key::Home => 216.,
                Key::End => 136.,
                _ => return false,
            };
            true
        });
        rt.frame(0.);
        rt.key(Key::Home.into());
        rt.frame(1. / 60.);
        rt.key(Key::Home.into());
        rt.frame(0.09);
        if rebuild_first {
            rt.key(Key::Home.into());
        }
        rt.key(Key::Tab.into());
        rt.key(last.into());
        rt.frame(1. / 60.);
        assert_eq!(rt.find("tail").unwrap().1, expected);
    }
}

#[test]
fn wheel_settles_paint_and_press_together_without_moving_find() {
    let mut rt = Runtime::new(
        String::new(),
        |_, _| {
            crate::col()
                .size(80., 30.)
                .scroll(crate::ScrollSpec::default())
                .children(['A', 'B'].map(|id| {
                    crate::row()
                        .key(id.to_string())
                        .size(80., 20.)
                        .fill(crate::Color::srgb_u8(23, 87, 70))
                        .on_press(move |log: &mut String| log.push(id))
                }))
        },
        (80., 30.),
        Env::new(false, 2.),
    );
    rt.frame(0.);
    rt.wheel(10., 10., -0.25);
    // A negative half-pixel translation settles towards zero. Reversing by
    // a quarter pixel releases only a quarter of the previous correction.
    let samples = if cfg!(target_os = "macos") {
        [(0., 40., "A"), (0., 40., "AA"), (0.08, 40., "AAA")]
    } else {
        [(0., 39.5, "B"), (0., 39.5, "BB"), (0.08, 40., "BBA")]
    };
    for (dt, bottom, picked) in samples {
        let edge = rt
            .drawn(dt, |frame, _| {
                let r = frame
                    .records
                    .iter()
                    .find(|r| r.color == 0x175746ff)
                    .unwrap();
                r.rect[1] + r.rect[3]
            })
            .unwrap();
        assert_eq!(edge, bottom);
        assert_eq!(rt.find("A"), Some((40., 9.75)));
        rt.pointer_down(10., 19.875);
        rt.pointer_up(10., 19.875);
        rt.frame(0.);
        assert_eq!(rt.state, picked);
    }
    rt.wheel(10., 10., 0.125);
    rt.frame(0.);
    assert_eq!(rt.find("A"), Some((40., 9.875)));
    rt.pointer_down(10., 20.03125);
    rt.pointer_up(10., 20.03125);
    rt.frame(0.);
    assert_eq!(
        rt.state,
        if cfg!(target_os = "macos") {
            "AAAB"
        } else {
            "BBAA"
        }
    );
}

#[test]
fn fast_pan_snaps_the_column_but_keeps_fractional_hit_edges() {
    for (scale, gap, painted, picks) in [
        (1., 1. / 60., 3., "ABBC"),
        if cfg!(target_os = "macos") {
            (1., 0.051, 3., "ABBC")
        } else {
            (1., 0.051, 2., "BBCC")
        },
        (2., 1. / 60., 2., "BBCC"),
    ] {
        let mut rt = Runtime::new(
            String::new(),
            |_, _| {
                crate::col()
                    .size(80., 30.)
                    .scroll(crate::ScrollSpec::default())
                    .children([('A', 20.5), ('B', 20.), ('C', 20.)].map(|(id, h)| {
                        crate::row()
                            .key(id.to_string())
                            .size(80., h)
                            .fill(crate::Color::srgb_u8(id as u8, 87, 70))
                            .on_press(move |log: &mut String| log.push(id))
                    }))
            },
            (80., 30.),
            Env::new(false, scale),
        );
        rt.frame(0.);
        for (dy, dt) in [(6., 1. / 60.), (6., 1. / 60.), (6.5, gap)] {
            rt.wheel(10., 10., -dy);
            rt.frame(dt);
        }
        assert_eq!(rt.find("B"), Some((40., 12.)));
        rt.drawn(0., |frame, _| {
            let b = frame
                .records
                .iter()
                .find(|r| r.color == 0x425746ff)
                .unwrap();
            assert_eq!((b.rect[1], b.rect[3]), (painted * scale, 20. * scale));
        })
        .unwrap();
        for y in [2., 2.5, 22., 22.5] {
            rt.pointer_down(10., y);
            rt.pointer_up(10., y);
        }
        rt.frame(0.);
        assert_eq!(rt.state, picks);
    }
}

#[test]
fn returning_scroll_restores_only_the_live_offset_not_a_removed_press() {
    for (reduced, frames, expected) in [
        (false, 17, 'C'),
        (false, 18, 'A'),
        (true, 10, 'C'),
        (true, 11, 'A'),
    ] {
        let mut rt = Runtime::new(
            ("list", String::new()),
            |s, _| {
                crate::col()
                    .size(80., 40.)
                    .key(s.0)
                    .scroll(crate::ScrollSpec::default())
                    .children(['A', 'B', 'C', 'D'].map(|id| {
                        crate::row()
                            .key(id.to_string())
                            .size(80., 20.)
                            .on_press(move |s: &mut (&'static str, String)| s.1.push(id))
                    }))
            },
            (80., 40.),
            Env::default(),
        );
        rt.set_system_reduced_motion(reduced);
        rt.on_key = Some(|s, event, _| {
            s.0 = match event.key {
                Key::Enter => "other",
                Key::Escape => "transient",
                _ => "list",
            };
            true
        });
        rt.frame(0.);
        rt.wheel(10., 10., -40.);
        rt.frame(0.);
        rt.pointer_down(10., 10.);
        rt.key(Key::Enter.into());
        rt.frame(1. / 60.);
        // Rebuild a third view without ever displaying it.
        rt.key(Key::Escape.into());
        rt.key(Key::Enter.into());
        for _ in 1..frames {
            rt.frame(1. / 60.);
        }
        assert_eq!(rt.find("A"), Some((40., 10.)));
        rt.key(Key::Home.into());
        rt.frame(1. / 60.);
        rt.pointer_up(10., 10.);
        rt.frame(0.);
        assert!(rt.state.1.is_empty());
        rt.pointer_down(10., 10.);
        rt.pointer_up(10., 10.);
        rt.frame(0.);
        assert_eq!(rt.state.1, expected.to_string());
    }
}

#[test]
fn native_notches_retarget_from_the_painted_row_and_leave_no_idle_frames() {
    use inuit_window::Frames;
    let mut rt = Runtime::new(
        String::new(),
        |_, _| {
            crate::col()
                .size(80., 40.)
                .scroll(crate::ScrollSpec::default())
                .children(('A'..='P').map(|id| {
                    crate::row()
                        .size(80., 20.)
                        .key(id.to_string())
                        .on_press(move |s: &mut String| s.push(id))
                }))
        },
        (80., 40.),
        Env::default(),
    );
    rt.frame(0.);
    rt.pointer_down(10., 10.);
    rt.native_wheel(10., 10., -120., true);
    rt.pointer_up(10., 10.);
    assert!(rt.needs_frame());
    let dt = 1. / 120.;
    for i in 0..10 {
        rt.advance_notch(if i == 0 { 0.24 } else { 0. }, dt);
        rt.frame(dt);
    }
    // 43.059 points into the first notch. A reversal continues forward
    // briefly, without redirecting a press made before the next redraw.
    assert!((rt.find("C").unwrap().1 - 6.941).abs() < 0.02);
    rt.native_wheel(10., 10., 120., true);
    rt.pointer_down(10., 10.);
    rt.advance_notch(0., dt);
    rt.frame(dt);
    assert!(rt.find("C").unwrap().1 < 0.);
    rt.pointer_up(10., 10.);
    rt.advance_notch(0.24, dt);
    rt.frame(dt);
    assert_eq!(rt.state, "C");
    assert_eq!(rt.find("A"), Some((40., 10.)));
    rt.frame(dt);
    assert!(!rt.needs_frame());
    rt.native_wheel(10., 10., -120., true);
    rt.native_wheel(10., 10., 120., true);
    assert!(!rt.needs_frame());
}

#[test]
fn a_fresh_wheel_pick_needs_both_a_hit_and_room_to_scroll() {
    for (start_y, offset, y, dy, last, center, presses) in [
        // The run continues strictly inside ten points of the first wheel.
        (49., 1., 39.01, -1., -1., 61., 0),
        (49., 1., 39., -1., -1., 63., 1),
        (49., 1., 38.99, -1., -1., 63., 1),
        (49., 1., 20., 0., -1., 63., 1),
        // A fresh zero can latch just short of the limit, but not at it.
        // A continuing run stays latched even at the limit.
        (96., 31., 49., 0., 1., 34., 0),
        (96., 32., 49., 0., 1., 32., 1),
        (49., 32., 49., 0., 1., 33., 0),
    ] {
        let mut rt = Runtime::new(
            0,
            |_, _| {
                crate::col()
                    .size(80., 144.)
                    .child(crate::row().size(80., 48.))
                    .child(
                        crate::col()
                            .size(80., 96.)
                            .scroll(crate::ScrollSpec::default())
                            .children(["A", "B", "C", "D"].map(|key| {
                                crate::row()
                                    .key(key)
                                    .size(80., 32.)
                                    .on_press(|n: &mut i32| *n += 1)
                            })),
                    )
            },
            (80., 144.),
            Env::default(),
        );
        rt.frame(0.);
        rt.wheel(72., start_y, -offset);
        rt.frame(0.);
        rt.pointer_down(72., 64.);
        rt.wheel(72., y, dy);
        rt.wheel(72., 46., last);
        rt.pointer_up(72., 64.);
        rt.frame(0.);
        assert_eq!(rt.find("A"), Some((40., center)), "wheel at {y}");
        assert_eq!(rt.state, presses, "wheel at {y}");
    }
}

#[test]
fn wheel_expiry_uses_the_accumulated_frame_clock() {
    let viewport = || {
        Runtime::new(
            (),
            |_, _| {
                crate::col()
                    .size(80., 80.)
                    .child(crate::row().size(80., 20.))
                    .child(
                        crate::col()
                            .size(80., 60.)
                            .scroll(crate::ScrollSpec::default())
                            .child(crate::row().key("row").size(80., 120.)),
                    )
            },
            (80., 80.),
            Env::default(),
        )
    };
    for (start, gap, offset) in [
        (0., 0.5, 52.),
        (0.6, 0.5 - 1e-9, 52.),
        (0.6, 0.5, 40.),
        (0.6, 0.5 + 1e-9, 40.),
    ] {
        let mut rt = viewport();
        rt.frame(0.);
        rt.frame(start);
        rt.wheel(40., 21., -40.);
        rt.frame(gap);
        rt.wheel(40., 19., -12.);
        rt.frame(0.);
        assert_eq!(rt.find("row"), Some((40., 80. - offset)), "{start} + {gap}");
    }
    for (start, end, offset) in [(0., 0.501, 52.), (0.1, 0.599, 40.), (5.007, 5.508, 52.)] {
        let mut rt = viewport();
        rt.frame(0.);
        replay(
            &mut rt,
            &[
                json!({"type":"wheel", "t":start, "x":40, "y":21, "dy":-40}),
                json!({"type":"wheel", "t":end, "x":40, "y":19, "dy":-12}),
            ],
        );
        assert_eq!(rt.find("row"), Some((40., 80. - offset)), "start {start}");
    }
}

#[test]
fn positioned_script_wheel_retracks_a_held_row_even_without_scrolling() {
    for (wheel_y, expected) in [(10., 1), (11., 0)] {
        let mut rt = Runtime::new(
            0,
            |_, _| {
                crate::col()
                    .size(80., 20.)
                    .scroll(crate::ScrollSpec::default())
                    .children(["first", "second"].map(|key| {
                        crate::row()
                            .key(key)
                            .size(80., 20.)
                            .focusable(true)
                            .on_press(|n: &mut i32| *n += 1)
                    }))
            },
            (80., 20.),
            Env::default(),
        );
        rt.frame(0.);
        replay(
            &mut rt,
            &[
                json!({"type":"down", "t":0.1, "x":40, "y":10}),
                json!({"type":"key", "t":0.2, "name":"Tab"}),
                json!({"type":"wheel", "t":0.3, "x":40, "y":wheel_y, "dy":0}),
                json!({"type":"up", "t":0.4, "x":40, "y":10}),
            ],
        );
        assert_eq!(rt.state, expected, "wheel at {wheel_y}");
    }
}

#[test]
fn scripted_wheel_uses_the_last_painted_row_until_the_tick_ends() {
    for (at, expected) in [(0.1, "AB"), (0.100000001, "AB"), (0.105, "BB")] {
        let mut rt = Runtime::new(
            String::new(),
            |_, _| {
                crate::col()
                    .size(80., 20.)
                    .scroll(crate::ScrollSpec::default())
                    .children(['A', 'B'].map(|id| {
                        crate::row()
                            .key(id.to_string())
                            .size(80., 20.)
                            .on_press(move |log: &mut String| log.push(id))
                    }))
            },
            (80., 20.),
            Env::default(),
        );
        rt.frame(0.);
        replay(
            &mut rt,
            &[
                json!({"type":"wheel", "t":0.1, "x":40, "y":10, "dy":-20}),
                json!({"type":"tap", "t":at, "x":40, "y":10}),
                json!({"type":"click", "t":0.6, "key":"B"}),
                json!({"type":"tap", "t":0.9, "key":"B"}),
                json!({"type":"wheel", "t":0.91, "x":40, "y":10, "dy":20}),
            ],
        );
        assert_eq!(rt.state, expected, "tap at {at}");
    }
}

#[cfg(target_os = "linux")]
#[test]
fn linux_scroll_distinguishes_detents_from_equal_point_distances() {
    let points = |lines, continuous, axis| {
        LinuxScroll {
            index: 0,
            lines,
            continuous,
        }
        .points(axis)
    };
    assert_eq!(points(Some(1.), false, 15.), (120., true));
    assert_eq!(points(Some(-1.), false, -16.), (-120., true));
    assert_eq!(points(Some(0.125), false, 2.), (15., true));
    assert_eq!(points(None, false, 15.), (15., false));
    assert_eq!(points(None, true, 1.25), (15., false));
    assert_eq!(points(Some(1.), true, 4.), (120., false));
}

#[cfg(all(test, target_os = "macos"))]
fn appkit_column() -> Runtime<String> {
    Runtime::new(
        String::new(),
        |_, _| {
            crate::col()
                .size(80., 40.)
                .scroll(crate::ScrollSpec::default())
                .children(('A'..='F').map(|id| {
                    crate::row()
                        .key(id.to_string())
                        .size(80., 20.)
                        .focusable(true)
                        .on_press(move |s: &mut String| s.push(id))
                }))
        },
        (80., 40.),
        Env::new(false, 2.),
    )
}

#[cfg(target_os = "macos")]
#[test]
fn appkit_lines_ease_but_equal_point_deltas_scroll_directly() {
    use inuit_window::Frames;
    let mut rt = appkit_column();
    let draw = |rt: &mut Runtime<String>, input: &[Input]| {
        Frames::frame(rt, 80., 40., 2., input, &mut |_| {}).unwrap();
    };
    let scroll = |dy| Input::Scroll {
        x: 40.,
        y: 20.,
        dx: 0.,
        dy,
    };
    rt.set_system_reduced_motion(true);
    draw(&mut rt, &[]);
    rt.macos_wheel_lines(vec![(1, 1.), (2, -0.5)]);
    draw(&mut rt, &[scroll(16.), scroll(16.), scroll(-8.)]);
    assert_eq!(rt.find("A"), Some((40., -26.)));
    draw(&mut rt, &[scroll(0.), scroll(16.)]);
    assert_eq!(rt.find("A"), Some((40., -42.)));

    rt.set_system_reduced_motion(false);
    draw(&mut rt, &[scroll(-100.)]);
    // The first notch is just below 0.01 device pixel at 2×; the second moves.
    for ticks in [8., 9.] {
        let lines = ticks / 65536.;
        rt.macos_wheel_lines(vec![(1, lines)]);
        draw(
            &mut rt,
            &[
                Input::PressDown(40., 20.),
                scroll(16. * lines),
                Input::PressUp(40., 20.),
            ],
        );
        assert_eq!(rt.state, "A");
        assert_eq!(rt.needs_frame(), ticks == 9.);
    }
}

#[cfg(target_os = "macos")]
#[test]
fn appkit_wheels_retrack_a_held_press_even_without_scrolling() {
    use inuit_window::Frames;
    let wheel = |y, dx, dy| Input::Scroll { x: 40., y, dx, dy };
    let back = wheel(20., 0., 0.);
    let away = wheel(21., 0., 0.);
    for (before, after, up, expected) in [
        (vec![], vec![back.clone()], 20., "AB"),
        (vec![], vec![away.clone()], 20., "B"),
        (vec![], vec![wheel(21., 3., 0.)], 20., "B"),
        (vec![], vec![wheel(96., 0., 4.)], 20., "B"),
        (vec![], vec![away.clone(), back.clone()], 20., "B"),
        (vec![away.clone()], vec![], 21., "AB"),
        (vec![away], vec![back], 20., "B"),
    ] {
        let mut rt = appkit_column();
        rt.set_system_reduced_motion(true);
        for input in [
            vec![],
            vec![Input::PressDown(40., 20.)],
            before,
            vec![Input::Key(inuit::Key::Tab); 2],
            after,
            vec![Input::PressUp(40., up), Input::Tap(40., 20.)],
        ] {
            Frames::frame(&mut rt, 80., 40., 2., &input, &mut |_| {}).unwrap();
        }
        assert_eq!(rt.state, expected);
    }
}

#[test]
fn wheel_keeps_batched_taps_on_the_painted_row() {
    use inuit_window::Frames;
    let mut rt = Runtime::new(
        String::new(),
        |_, _| {
            crate::col()
                .size(80., 80.)
                .child(
                    crate::el()
                        .size(80., 20.)
                        .on_press(|log: &mut String| log.push('H')),
                )
                .child(
                    crate::col()
                        .size(80., 40.)
                        .scroll(crate::ScrollSpec::default())
                        .children(['A', 'B', 'C', 'D'].map(|id| {
                            crate::row()
                                .key(id.to_string())
                                .size(80., 20.)
                                .on_press(move |log: &mut String| log.push(id))
                        })),
                )
        },
        (80., 80.),
        Env::default(),
    );
    rt.on_key = Some(|log, _, _| {
        log.push('K');
        true
    });
    let mut send = |events: &[Input]| {
        Frames::frame(&mut rt, 80., 80., 2., events, &mut |_| {}).unwrap();
        rt.state.clone()
    };
    let wheel = |y, dy| Input::Scroll {
        x: 60.,
        y,
        dx: 0.,
        dy,
    };
    let tap = Input::Tap(60., 60.);
    send(&[]);
    assert_eq!(
        send(&[wheel(60., 20.), Input::Key(inuit::Key::Down), tap.clone()]),
        "KA"
    );
    assert_eq!(
        send(&[wheel(120., 20.), Input::Tap(60., 120.), tap.clone()]),
        "KAB"
    );
    send(&[Input::PressDown(60., 60.), wheel(60., 4.), wheel(60., -4.)]);
    assert_eq!(send(&[Input::PressUp(60., 60.)]), "KAB");
    send(&[Input::PressDown(60., 20.), wheel(60., 100.)]);
    assert_eq!(send(&[Input::PressUp(60., 20.), tap]), "KABHC");
    send(&[Input::PressDown(60., 60.), wheel(60., 4.)]);
    assert_eq!(send(&[Input::PressUp(60., 60.)]), "KABHCC");
    // Movement off the bottom and back cancels both holds, even though
    // neither change survives the conversion to layout's f32 offset.
    for dy in [-1e-7, 1e-7] {
        send(&[Input::PressDown(60., 60.), wheel(60., dy)]);
        assert_eq!(send(&[Input::PressUp(60., 60.)]), "KABHCC");
    }
    send(&[Input::PressDown(60., 60.), wheel(60., 1e-7)]);
    assert_eq!(send(&[Input::PressUp(60., 60.)]), "KABHCCC");
}

#[test]
fn a_held_press_tracks_motion_not_the_keyboard_reveal() {
    use inuit::Input::{Drag, PressDown, PressUp, Tap, Text};
    use inuit_window::Frames;

    let tab = Input::Key(inuit::Key::Tab);
    let away = Drag(40., 21.);
    let back = Drag(40., 20.);
    for (tabs, before, after, up, expected) in [
        (2, vec![], vec![], 20., "AB"),
        (2, vec![], vec![back.clone()], 20., "AB"),
        (2, vec![], vec![away.clone(), back.clone()], 20., "B"),
        (2, vec![], vec![away.clone()], 21., "B"),
        (2, vec![away.clone()], vec![], 21., "AB"),
        (2, vec![away.clone()], vec![back.clone()], 20., "B"),
        (2, vec![away.clone(), back.clone()], vec![], 20., "AB"),
        // Once A leaves the retained paint band Rune uses its layout target.
        (
            4,
            vec![],
            vec![Text("r".into()), away.clone(), back.clone()],
            20.,
            "rAD",
        ),
        (4, vec![], vec![away, back], 20., "AD"),
        (4, vec![], vec![], 60., "D"),
    ] {
        let mut rt = Runtime::new(
            String::new(),
            |_, _| {
                crate::col()
                    .size(80., 40.)
                    .scroll(crate::ScrollSpec::default())
                    .children(['A', 'B', 'C', 'D', 'E'].map(|id| {
                        crate::row()
                            .key(id.to_string())
                            .size(80., 20.)
                            .focusable(true)
                            .on_press(move |s: &mut String| s.push(id))
                    }))
            },
            (80., 40.),
            Env::new(false, 2.),
        );
        rt.on_key = Some(|s, event, _| {
            let Key::Text(text) = &event.key else {
                return false;
            };
            s.push_str(text);
            true
        });
        rt.set_system_reduced_motion(true);
        for events in [
            vec![],
            vec![PressDown(40., 20.)],
            before,
            vec![tab.clone(); tabs],
            after,
            vec![PressUp(40., up), Tap(40., 20.)],
        ] {
            Frames::frame(&mut rt, 80., 40., 2., &events, &mut |_| {}).unwrap();
        }
        assert_eq!(rt.state, expected);
    }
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
fn pressable_stacks_keep_their_cross_axis_alignment() {
    use crate::{col, row};
    let mut rt = Runtime::new(
        false,
        |_, _| {
            let strip = || row().size(32., 60.);
            row().size(120., 120.).center().children([
                row().size(40., 40.).on_press(|_: &mut bool| {}).child(
                    strip()
                        .key("overflow")
                        .on_press(|hit: &mut bool| *hit = true),
                ),
                col()
                    .size(40., 40.)
                    .on_press(|_: &mut bool| {})
                    .child(row().h(20.).child(row().key("marker").size(12., 12.))),
                row()
                    .size(40., 40.)
                    .center()
                    .on_press(|_: &mut bool| {})
                    .child(strip().key("center")),
            ])
        },
        (120., 120.),
        Env::new(false, 1.),
    );
    rt.frame(0.);
    assert_eq!(rt.find("overflow"), Some((16., 70.)));
    assert_eq!(rt.find("marker"), Some((46., 46.)));
    assert_eq!(rt.find("center"), Some((100., 60.)));
    rt.pointer_down(24., 95.);
    rt.pointer_up(24., 95.);
    rt.frame(0.);
    assert!(rt.state);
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
    let before = rt.drawn(0., |frame, _| inuit::software(&frame)).unwrap();
    rt.click("enable");
    assert!(rt.state);
    let after = rt.drawn(0., |frame, _| inuit::software(&frame)).unwrap();
    assert!(before == after, "on_press changed the box pixels");
    rt.click("plain");
    assert!(!rt.state);
}

#[test]
fn a_settled_redraw_keeps_the_coverage_of_the_first_projected_size() {
    use crate::{El, TextStyle, el, row, text};
    use inuit_window::Frames;

    fn view(size: &f32, cx: &mut Cx<f32>) -> El {
        let spacer = if cx.system_dark() { 8.035 } else { 8. };
        row()
            .size(168., 24.)
            .child(text("A").size(130., 24.).font(TextStyle::new(*size, 300.)))
            .child(el().size(spacer, 2.))
    }
    let draw = |rt: &mut Runtime<f32>| {
        let mut ink = Vec::new();
        Frames::frame(rt, 168., 24., 1., &[], &mut |src| {
            let glyph = src
                .records
                .iter()
                .find(|r| r.operation() == inuit_scene::op::BLIT)
                .unwrap();
            let page = &src.masks[glyph.extra as usize];
            let [x, y, w, h] = glyph.detail.map(|n| n as usize);
            for row in y..y + h {
                let start = row * page.width as usize + x;
                ink.extend_from_slice(&page.pixels[start..start + w]);
            }
        })
        .unwrap();
        ink
    };
    let new = |size, dark| Runtime::new(size, view, (168., 24.), Env::new(dark, 1.));
    let mut rt = new(13., false);
    rt.set_system_reduced_motion(true);
    let host = draw(&mut rt);
    // These sizes share a cache key, but the fractional spacer first needs
    // a projected draw at 13.01, after the host has already painted 13.
    let projected = draw(&mut new(13.01, true));
    assert_ne!(projected, host);
    rt.state = 13.01;
    rt.set_system_dark(true);
    assert_eq!(draw(&mut rt), projected);
    assert_eq!(draw(&mut rt), projected);
    rt.state = 13.;
    rt.set_system_dark(false);
    assert_eq!(draw(&mut rt), host);
    rt.set_system_dark(true);
    assert_eq!(draw(&mut rt), projected);
}

#[test]
fn a_late_press_follows_the_first_removed_ancestor() {
    use crate::{Color, col, el};
    for reduced in [false, true] {
        for (age, remove_group, peer) in [(10, false, true), (150, false, false), (150, true, true)]
        {
            let mut rt = Runtime::new(
                (0, false),
                |s, _| {
                    let mut seat = col().size(80., 40.);
                    if s.0 > 0 {
                        let mut group = col()
                            .key("group")
                            .size(80., 40.)
                            .fill(Color::srgb_u8(20, 30, 40));
                        if s.0 == 2 {
                            group = group.child(
                                el().key("tile")
                                    .size(60., 16.)
                                    .focusable(true)
                                    .on_press(|_: &mut (i32, bool)| {}),
                            );
                        }
                        seat = seat.child(group);
                    }
                    col().size(100., 100.).child(seat).child(
                        el().key("peer")
                            .size(60., 16.)
                            .focusable(true)
                            .on_press(|s: &mut (i32, bool)| s.1 = true),
                    )
                },
                (100., 100.),
                Env::new(false, 1.),
            );
            rt.set_system_reduced_motion(reduced);
            rt.on_key = Some(|_, e, tx| {
                if e.key == Key::Up {
                    tx.live_only();
                }
                true
            });
            rt.frame(0.);
            rt.state.0 = 1;
            rt.set_system_dark(true);
            rt.frame(age as f64 / 1000.);
            rt.state.0 = 2;
            rt.set_system_dark(false);
            rt.frame(0.);
            rt.state.0 = if remove_group { 0 } else { 1 };
            rt.set_system_dark(true);
            rt.key(Key::Up.into());
            rt.pointer_down(20., 6.);
            rt.frame(0.02);
            rt.frame(0.03);
            rt.key(Key::Text("z".into()).into());
            rt.key(Key::Text(" ".into()).into());
            rt.frame(0.);
            assert_eq!(rt.state.1, peer, "{reduced} {age} {remove_group}");
        }
    }
}

#[test]
fn a_reversing_clip_carries_its_pixel_correction_without_moving_the_target() {
    use crate::{col, el};
    let mut rt = Runtime::new(
        0,
        |_, cx| {
            let shifted = cx.system_dark();
            col()
                .size(100., 100.)
                .child(el().size(1., if shifted { 14. } else { 0. }))
                .child(
                    col()
                        .size(80., 24.)
                        .clip_rounded(2.)
                        .child(el().size(1., if shifted { 34. } else { 0. }))
                        .child(
                            el().key("tile")
                                .size(60., 16.)
                                .on_press(|n: &mut i32| *n += 1),
                        ),
                )
        },
        (100., 100.),
        Env::new(false, 1.),
    );
    rt.frame(0.);
    rt.set_system_dark(true);
    rt.frame(0.1);
    rt.set_system_dark(false);
    rt.frame(0.012);
    assert_eq!(rt.find("tile"), Some((30., 39.328125)));
    for y in [33.421875, 33.4375] {
        rt.pointer_down(20., y);
        rt.pointer_up(20., y);
        rt.frame(0.);
        assert_eq!(rt.state, 1);
    }
}

#[test]
fn a_tile_moving_out_of_a_clip_is_drawn_and_pressed_until_it_leaves() {
    use crate::{Color, col, el};
    use inuit::Input::{PressDown, PressUp, Tap};
    use inuit_window::Frames;

    let mut rt = Runtime::new(
        0,
        |_, cx| {
            col()
                .size(80., 72.)
                .fill(Color::srgb_u8(255, 255, 255))
                .child(
                    col()
                        .size(80., 24.)
                        .clip_rounded(6.)
                        .child(el().size(1., if cx.system_dark() { 40. } else { 0. }))
                        .child(
                            el().key("tile")
                                .size(64., 20.)
                                .fill(Color::srgb_u8(16, 98, 220))
                                .on_press(|n: &mut i32| *n += 1),
                        ),
                )
        },
        (80., 72.),
        Env::new(false, 2.),
    );
    rt.frame(0.);
    rt.set_system_dark(true);
    rt.frame(0.04);
    // The destination has already been culled. Only the moving layout can
    // paint the tile at y=21, and the parent clips the same tile at y=24.
    let pixels = rt.drawn(0., |f, _| inuit::software(&f)).unwrap();
    let sample = |y: usize| (y * 160 + 24) * 4;
    assert_eq!(&pixels[sample(42)..sample(42) + 3], &[220, 98, 16]);
    assert_eq!(&pixels[sample(50)..sample(50) + 3], &[255, 255, 255]);
    assert!(rt.needs_frame());
    let events = [
        Tap(24., 42.),
        Tap(24., 50.),
        PressDown(24., 42.),
        PressUp(24., 46.),
        PressDown(24., 42.),
        PressUp(24., 50.),
    ];
    Frames::frame(&mut rt, 80., 72., 2., &events, &mut |_| {}).unwrap();
    assert_eq!(rt.state, 2);
    rt.frame(1.5);
    assert!(!rt.needs_frame());
    assert_eq!(rt.find("tile"), Some((32., 50.)));
    Frames::frame(&mut rt, 80., 72., 2., &events, &mut |_| {}).unwrap();
    assert_eq!(rt.state, 2);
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
    send(
        &mut rt,
        100.,
        1.,
        &[PressDown(50., 20.), PressUp(110., 20.)],
    );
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
    // C takes A's place once the reorder settles.
    rt.frame(1.5);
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
        // Once CBA settles, the same positions hold C and A.
        rt.frame(1.5);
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
            // The next row starts at the previous successful layout's destination.
            rt.frame(1.5);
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
        // Let B reach its new position before pressing it there.
        rt.frame(1.5);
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
        // 0: ABC. 1: BCA, too large while `heavy`. 2: CAB. 3: ABC with A focus-only.
        order: usize,
        heavy: bool,
        actions: Vec<String>,
    }
    fn view(s: &State, _: &mut Cx<State>) -> El {
        let ids = ["ABC", "BCA", "CAB", "ABC"][s.order];
        col()
            .size(4000., 4000.)
            .child(row().size(240., 40.).children(ids.chars().map(|id| {
                let tile = el().key(id.to_string()).size(80., 30.);
                if s.order == 3 && id == 'A' {
                    return tile.focusable(true);
                }
                tile.on_press(move |s: &mut State| s.actions.push(format!("press:{id}")))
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
        rt.on_key = Some(|s: &mut State, event: &KeyEvent, tx: &mut Tx| {
            if let Key::Text(text) = &event.key {
                match text.as_str() {
                    "bad" => {
                        s.order = 1;
                        s.heavy = true;
                    }
                    "fit" => s.heavy = false,
                    "live" => tx.live_only(),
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
    // A's hold survives refusal, but only a fit rebuild can supply the release.
    for (order, fit) in [(0, false), (0, true), (3, true)] {
        let mut rt = new();
        rt.state.order = order;
        frame(&mut rt, &[]).unwrap();
        rt.pointer_down(15., 15.);
        rt.key(Key::Text("bad".into()).into());
        refused(frame(&mut rt, &[]));
        if fit {
            rt.key(Key::Text("fit".into()).into());
        }
        rt.key(Key::Text("live".into()).into());
        rt.pointer_up(15., 15.);
        rt.frame(0.);
        let expected = if fit && order == 0 {
            vec!["press:A"]
        } else {
            vec![]
        };
        assert_eq!(rt.state.actions, expected);
    }

    // A queued release can rebind to A in the oversized view before it draws.
    // Neither a hold across keys nor an immediate click may use that handler.
    let mut rt = new();
    frame(&mut rt, &[]).unwrap();
    rt.pointer_down(15., 15.);
    rt.key(Key::Text("bad".into()).into());
    rt.key(Key::Text("bad".into()).into());
    rt.pointer_up(15., 15.);
    rt.pointer_down(15., 15.);
    rt.pointer_up(15., 15.);
    rt.key(Key::Text("small".into()).into());
    rt.key(Key::Text("small".into()).into());
    rt.pointer_down(15., 15.);
    rt.pointer_up(15., 15.);
    frame(&mut rt, &[]).unwrap();
    assert_eq!(rt.state.actions, ["press:A"]);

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

    // A refused frame preserves the native hold but cannot enable A.
    for order in [0, 3] {
        let mut rt = new();
        rt.state.order = order;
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
        let expected = if order == 0 { vec!["press:A"] } else { vec![] };
        assert_eq!(rt.state.actions, expected);
    }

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
