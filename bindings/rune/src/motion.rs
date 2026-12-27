//! Rune moves layout edges in parent space. Paint, lookup and input share
//! box geometry. Pointer routing also follows Rune's rectangular hit clips.
use super::{FocusOrder, PathPart};
use inuit::Frame;
use inuit_core::{
    math::Rect,
    scratch::{Full, Scratch},
    tree::{Family, Kind, Size},
};
use inuit_scene::{DrawRecord, op};
use inuit_text::{Face, GlyphMask, MaskPage, MaskSource, Placed, ScratchMasks};
use std::{cell::OnceCell, collections::HashMap, rc::Rc, time::Instant};

const RATE: f32 = std::f32::consts::TAU / 0.30;

// Snap both edges in content space, keeping the target size within two grid steps.
pub(super) fn painted_edges(origin: f32, extent: f32, size: f32, scale: f32) -> [f32; 2] {
    let q = 64. * scale;
    let grid = |v: f32| (v * q).round() / q;
    let start = grid(origin);
    let mut stop = grid(origin + extent);
    let target = grid(size / scale);
    if ((stop - start) - target).abs() * scale < 1. / 32. {
        stop = grid(start + target);
    }
    [start * scale, stop * scale]
}

// Match rune-motion's rounding (see RUNE-LICENSE). Split e^-x into a power
// of two and the degree-six series on ±ln(2)/2.
fn attenuation(x: f32) -> f32 {
    let madd = |a: f32, b: f32, c: f32| {
        if cfg!(any(target_arch = "aarch64", target_feature = "fma")) {
            a.mul_add(b, c)
        } else {
            a * b + c
        }
    };
    const HIGH: f32 = 45426. / 65536.;
    const LOW: f32 = (std::f64::consts::LN_2 - HIGH as f64) as f32;
    let n = (x * std::f32::consts::LOG2_E).round();
    let r = madd(n, LOW, madd(n, HIGH, -x));
    let square = r * r;
    let mut series = 1. / 720.;
    for (even, odd) in [(1. / 24., 1. / 120.), (0.5, 1. / 6.), (1., 1.)] {
        series = madd(square, series, madd(r, odd, even));
    }
    series * f32::from_bits((127 - n as u32) << 23)
}

#[derive(Clone, Copy, Default)]
struct Spring {
    since: f64,
    a: f32,
    b: f32,
}

impl Spring {
    // Displacement and its derivative on the default critically damped spring.
    fn sample(self, now: f64, eps: f32) -> (f32, f32) {
        let Self { since, a, b } = self;
        let age = now - since;
        let t = age as f32;
        if (a == 0. && b == 0.) || RATE * t > 87. {
            return (0., 0.);
        }
        // A reversal may cross the target and move away again. Settle only
        // when the entire remaining tail fits, using Rune's f64 clock.
        let rate = f64::from(RATE);
        let decay = (-rate * age).exp();
        let settled = |a: f32, b: f32, limit: f32| {
            let (a, b, limit) = (f64::from(a), f64::from(b), f64::from(limit));
            if (a + b * age).abs() * decay > limit {
                return false;
            }
            let peak = if b == 0. { -1. } else { 1. / rate - a / b };
            peak <= age || (a + b * peak).abs() * (-rate * peak).exp() <= limit
        };
        let slope = b - RATE * a;
        if settled(a, b, eps) && settled(slope, -RATE * b, eps * 10.) {
            return (0., 0.);
        }
        let decay = attenuation(RATE * t);
        ((a + b * t) * decay, (slope - RATE * b * t) * decay)
    }
}

struct Slot {
    parent: u32,
    id: PathPart,
    target: [f32; 4],
    springs: Option<Box<[Spring; 4]>>,
    unseen: Option<(f32, f32)>,
    focusable: bool,
}

impl Slot {
    fn hidden(&self, clip: Rect, top: f32, bottom: f32, margin: f32) -> bool {
        self.unseen.is_some_and(|(start, end)| {
            end.max(bottom) <= clip.y - margin || start.min(top) >= clip.bottom() + margin
        })
    }

    fn retarget(&mut self, to: [f32; 4], now: f64, eps: f32, reduced: bool) {
        if self.target == to {
            return;
        }
        if reduced && self.springs.is_none() {
            self.target = to;
            return;
        }
        let springs = self.springs.get_or_insert_with(Default::default);
        for (k, edge) in springs.iter_mut().enumerate() {
            if self.target[k] != to[k] {
                if reduced {
                    *edge = Spring::default();
                } else {
                    let (dx, velocity) = edge.sample(now, eps);
                    let a = self.target[k] + dx - to[k];
                    *edge = Spring {
                        since: now,
                        a,
                        b: velocity + RATE * a,
                    };
                }
            }
        }
        self.target = to;
    }
}

// Rune snaps a clip's edges in device pixels, separately from the box
// returned by find(). Carry the correction through a change of destination.
struct ClipGlide {
    rest: [f32; 4],
    span: [f32; 4],
    from: [f32; 4],
}

impl ClipGlide {
    fn correction(&self, edges: [f32; 4]) -> [f32; 4] {
        std::array::from_fn(|k| {
            let to = (self.rest[k] + 0.5).floor() - self.rest[k];
            let left = if self.span[k].abs() > 1. / 64. {
                ((edges[k] - self.rest[k]) / self.span[k]).clamp(-1., 1.)
            } else {
                0.
            };
            ((to + (self.from[k] - to) * left) * 64.).round() / 64.
        })
    }
}

// The wheel translates the whole column. In device pixels, release a previous
// snap over one pixel of travel, then ease back to the grid after a quiet frame.
#[derive(Default)]
enum ScrollPhase {
    #[default]
    Rest,
    Moving {
        from: f32,
        travel: f32,
    },
    Settling {
        from: f32,
        since: f64,
    },
}

// Rune measures direct travel in device pixels. The first change anchors the
// clock; two consecutive speeds are needed before the column can snap.
#[derive(Default)]
struct DirectPan {
    age: f64,
    speed: Option<f32>,
    fast: bool,
}

#[derive(Default)]
struct ScrollGlide {
    pan: Option<DirectPan>,
    raw: f32,
    correction: f32,
    phase: ScrollPhase,
    retained: (f32, f32),
}

impl ScrollGlide {
    fn translation(offset: f32) -> f32 {
        (-offset * 64.).round() / 64.
    }

    // Rune retains half a scrollport on either side until the visible
    // interval leaves the band. Inserting a row doesn't invalidate it.
    fn retain_band(&mut self, port: Rect, scale: f32, translation: f32) {
        let top = port.y - translation;
        let bottom = top + port.h;
        let (lo, hi) = self.retained;
        let pad = (port.h * 0.5).clamp(32. * scale, 2048. * scale);
        if top < lo || bottom > hi || hi - lo > port.h + pad * 3. + 8. || hi <= lo {
            self.retained = (top - pad, bottom + pad);
        }
    }

    fn step(&mut self, offset: f32, now: f64, settle: bool) -> f32 {
        const EPS: f32 = 1. / 256.;
        let raw = Self::translation(offset);
        let distance = (raw - self.raw).abs();
        self.raw = raw;
        let rest = (raw + 0.5).floor() - raw;
        if settle {
            self.pan = None;
        }
        if settle || self.pan.as_ref().is_some_and(|p| p.fast) {
            self.phase = ScrollPhase::Rest;
            self.correction = rest;
        } else if distance != 0. {
            let (from, travel) = match self.phase {
                ScrollPhase::Moving { from, travel } => (from, travel + distance),
                _ => (self.correction, distance),
            };
            self.correction = from * (1. - travel).max(0.);
            if self.correction.abs() < EPS {
                self.correction = 0.;
            }
            self.phase = ScrollPhase::Moving { from, travel };
        } else {
            match self.phase {
                ScrollPhase::Moving { .. } => {
                    self.phase = ScrollPhase::Settling {
                        from: self.correction,
                        since: now,
                    };
                }
                ScrollPhase::Settling { from, since } => {
                    let t = ((now - since) / 0.08).clamp(0., 1.) as f32;
                    let smooth = t * t * (3. - 2. * t);
                    self.correction = ((from + (rest - from) * smooth) * 64.).round() / 64.;
                }
                ScrollPhase::Rest => {}
            }
        }
        if distance == 0. && (self.correction - rest).abs() < EPS {
            self.correction = rest;
            self.phase = ScrollPhase::Rest;
        }
        self.correction
    }
}

#[derive(Default)]
pub(super) struct Motion {
    scroll: ScrollGlide,
    clips: HashMap<usize, ClipGlide>,
    slots: Vec<Slot>,
    now: f64,
    window: Option<Instant>,
    pub running: bool,
    pub viewport_moving: bool,
    pub settle: bool,
}

impl Motion {
    pub fn headless(&mut self, dt: f64) {
        self.window = None;
        self.age_pan(dt.max(0.));
    }

    fn age_pan(&mut self, elapsed: f64) {
        if let Some(pan) = &mut self.scroll.pan {
            pan.age += elapsed;
            if pan.age > 0.05 {
                self.scroll.pan = None;
            }
        }
    }

    pub fn reveal_pan(&mut self, port: Rect, scale: f32, offset: f32) {
        let translation = ScrollGlide::translation(offset * scale);
        self.scroll.retain_band(port, scale, translation);
        if translation != self.scroll.raw {
            self.scroll.pan = Some(DirectPan::default());
        }
    }

    pub fn direct_pan(&mut self, offset: Option<f32>) {
        let Some(offset) = offset else {
            self.scroll.pan = None;
            return;
        };
        let raw = ScrollGlide::translation(offset);
        let distance = (raw - self.scroll.raw).abs();
        if distance == 0. {
            return;
        }
        let pan = self.scroll.pan.get_or_insert_default();
        if pan.age <= 1e-6 {
            *pan = DirectPan::default();
        } else {
            let speed = (f64::from(distance) / pan.age) as f32;
            let speed = pan.speed.map_or(speed, |last| last * 0.5 + speed * 0.5);
            pan.fast = pan.speed.is_some() && speed >= if pan.fast { 200. } else { 320. };
            pan.speed = Some(speed);
            pan.age = 0.;
        }
    }

    // Rune gives new motion at most one 120 Hz step. Only motion already
    // under way catches up for the part of the gap before the input batch.
    pub fn begin_window(&mut self) -> (f64, f64, f64) {
        let now = Instant::now();
        let elapsed = self
            .window
            .replace(now)
            .map_or(0., |last| now.duration_since(last).as_secs_f64());
        self.age_pan(elapsed);
        let gap = elapsed.min(0.25);
        let dt = gap.min(1. / 120.);
        if self.running {
            self.now += gap - dt;
        }
        (gap - dt, dt, elapsed)
    }

    pub fn focus_color(&self, dark: bool) -> u32 {
        #[cfg(target_os = "macos")]
        if self.window.is_some() {
            use objc2_app_kit::{NSColor, NSColorSpace};
            if let Some(c) = NSColor::keyboardFocusIndicatorColor()
                .colorUsingColorSpace(&NSColorSpace::sRGBColorSpace())
            {
                return u32::from_be_bytes(
                    [
                        c.redComponent(),
                        c.greenComponent(),
                        c.blueComponent(),
                        c.alphaComponent(),
                    ]
                    .map(|v| (255. * v).round() as u8),
                );
            }
        }
        // Rune's default system accent at half opacity.
        if dark { 0x0a84ff80 } else { 0x007aff80 }
    }

    pub fn translation(&self) -> f32 {
        self.scroll.raw + self.scroll.correction
    }

    // A culled row has no hit record. Rune retracks an existing capture
    // against its unscrolled layout target, never a new press.
    pub fn culled_target(&self, index: usize) -> Option<Rect> {
        let slot = self.slots.get(index)?;
        slot.unseen?;
        let [x, y, right, bottom] = slot.target;
        let mut rect = Rect::new(x, y, right - x, bottom - y);
        let mut parent = slot.parent;
        while parent != 0 {
            let slot = &self.slots[parent as usize];
            rect.x += slot.target[0];
            rect.y += slot.target[1];
            parent = slot.parent;
        }
        Some(rect)
    }

    // Sample only the focused row and its ancestors inside the viewport.
    pub fn reveal_shift(&self, mut node: u32, port: u32, scale: f32, dt: f64) -> [f32; 2] {
        let end = self.now + dt.max(0.);
        let eps = 1. / (128. * scale.clamp(1., 1e6));
        let mut shift = [0.; 2];
        let mut bottom = 3;
        while node != port && node != 0 {
            let Some(slot) = self.slots.get(node as usize) else {
                return [0.; 2];
            };
            if let Some(springs) = &slot.springs {
                shift[0] += springs[1].sample(end, eps).0;
                shift[1] += springs[bottom].sample(end, eps).0;
            }
            bottom = 1;
            node = slot.parent;
        }
        shift
    }

    pub fn retarget(
        &mut self,
        frame: &Frame<'_>,
        order: &FocusOrder,
        reduced: bool,
        rebuilt: bool,
    ) {
        let scale = frame.screen.scale;
        let eps = 1. / (128. * scale.clamp(1., 1e6));
        let nodes = frame.screen.nodes;
        let layout = frame.layout.nodes;
        let local = |i: usize| {
            let r = layout[i].rect;
            let parent = &layout[nodes[i].parent as usize];
            let x = (r.x - parent.rect.x) / scale;
            // Scroll translates the content immediately, outside layout springs.
            let y = (r.y - parent.rect.y + parent.scroll) / scale;
            [x, y, x + r.w / scale, y + r.h / scale]
        };
        let name = |i: usize| {
            let key = nodes[i].key;
            (i != 0 && order.is_named(i, key)).then_some(key)
        };
        let same = self.slots.len() == nodes.len()
            && self.slots.iter().enumerate().all(|(i, slot)| {
                slot.parent == nodes[i].parent
                    && match &slot.id {
                        PathPart::Key(key) => name(i) == Some(key),
                        PathPart::Position(_) => name(i).is_none(),
                    }
            });
        if !same {
            // Parents precede children, but sibling ranges can move. Follow the
            // previous parent's index, never a leaf key alone or a joined path.
            let mut old = HashMap::with_capacity(self.slots.len());
            for (i, slot) in self.slots.drain(..).enumerate().skip(1) {
                old.entry((slot.parent, slot.id))
                    .and_modify(|v| *v = None)
                    .or_insert(Some((i as u32, slot.target, slot.springs, slot.unseen)));
            }
            let mut matched = vec![None; nodes.len()];
            // Inuit's synthetic screen is its own parent, not the view's #0.
            matched[0] = Some(0);
            self.slots = Vec::with_capacity(nodes.len());
            for (i, node) in nodes.iter().enumerate() {
                let parent = node.parent;
                let id = match name(i) {
                    Some(key) => PathPart::Key(key.into()),
                    None => PathPart::Position(
                        i.saturating_sub(nodes[parent as usize].first_child as usize),
                    ),
                };
                let source = if i == 0 {
                    None
                } else {
                    matched[parent as usize]
                };
                let identity = (source.unwrap_or_default(), id);
                let (target, springs, unseen) =
                    match source.and_then(|_| old.remove(&identity)).flatten() {
                        Some((previous, target, springs, unseen)) => {
                            matched[i] = Some(previous);
                            (target, springs, unseen)
                        }
                        None => (local(i), None, None),
                    };
                self.slots.push(Slot {
                    parent,
                    id: identity.1,
                    target,
                    springs,
                    unseen,
                    focusable: false,
                });
            }
            if !self.clips.is_empty() {
                let mut old_clips = std::mem::take(&mut self.clips);
                self.clips = matched
                    .into_iter()
                    .enumerate()
                    .filter_map(|(i, old)| Some((i, old_clips.remove(&(old? as usize))?)))
                    .collect();
            }
        }
        // The sweep includes four points for a possible focus ring, even
        // when the row isn't focused (Rune unseen_presence/lazy.rs).
        if rebuilt {
            for row in order.targets.iter().filter_map(|t| t.reveal) {
                self.slots[row.node as usize].focusable = true;
            }
        }
        // A routed key can commit a new layout before the next key in the
        // same frame. Consume last paint's visibility once, at that first
        // destination. Later commits retarget from there without advancing time.
        let mut clip = None;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let r = layout[i].rect;
            if nodes[i].kind == Kind::Scroll {
                clip = Some(layout[i].clip.unwrap_or(r));
            }
            let margin = if slot.focusable { 4. * scale } else { 0. };
            let hidden = rebuilt && clip.is_some_and(|c| slot.hidden(c, r.y, r.bottom(), margin));
            slot.focusable = false;
            slot.unseen = None;
            if self.settle || hidden {
                slot.target = local(i);
                slot.springs = None;
            } else {
                slot.retarget(local(i), self.now, eps, reduced);
            }
        }
    }

    pub fn place(
        &mut self,
        frame: &Frame<'_>,
        order: &FocusOrder,
        reduced: bool,
        dt: f64,
        rebuilt: bool,
    ) -> Pose {
        // A wheel or spring tick alone doesn't change local layout targets.
        if rebuilt || self.settle {
            self.retarget(frame, order, reduced, rebuilt);
        }
        let scale = frame.screen.scale;
        let eps = 1. / (128. * scale.clamp(1., 1e6));
        let nodes = frame.screen.nodes;
        let layout = frame.layout.nodes;
        let settle = std::mem::take(&mut self.settle);
        let end = self.now + dt.max(0.);
        self.running = false;
        self.viewport_moving = false;
        let mut origins: Vec<([f64; 2], bool)> = Vec::with_capacity(nodes.len());
        let mut rects = Vec::new();
        let mut clips = Vec::new();
        let mut shifts = Vec::new();
        let mut viewport = None;
        for (i, slot) in self.slots.iter_mut().enumerate() {
            let parent = slot.parent as usize;
            let scrolled = i != 0 && (Some(parent) == viewport || origins[parent].1);
            if nodes[i].kind == Kind::Scroll {
                viewport = Some(i);
                let port = layout[i].clip.unwrap_or(layout[i].rect);
                // Rune's default macOS font smoothing uses atlas masks. Its
                // rigid scroll translation snaps even during a slow pan.
                let shift = self.scroll.step(
                    layout[i].scroll,
                    end,
                    settle || reduced || cfg!(target_os = "macos"),
                );
                self.running |= !matches!(self.scroll.phase, ScrollPhase::Rest);
                self.scroll
                    .retain_band(port, scale, self.scroll.raw + shift);
                if shift != 0. {
                    shifts.resize(nodes.len(), 0.);
                }
            } else if scrolled && !shifts.is_empty() {
                shifts[i] = self.scroll.correction;
            }
            let r = layout[i].rect;
            let mut edges = slot.target;
            if let Some(springs) = &slot.springs {
                let mut moving = false;
                for (edge, spring) in edges.iter_mut().zip(springs.iter()) {
                    let (dx, v) = spring.sample(end, eps);
                    *edge += dx;
                    moving |= dx != 0. || v != 0.;
                }
                if !moving {
                    slot.springs = None;
                }
                self.running |= moving;
                self.viewport_moving |= moving && (scrolled || viewport == Some(i));
            }
            // Compose unsnapped parent origins in points. Rune rounds only
            // after translating the local box, with the size held steady
            // within two grid steps so a translation cannot jitter in width.
            let parent = if i == 0 { [0.; 2] } else { origins[parent].0 };
            let origin = [
                parent[0] + f64::from(edges[0]),
                parent[1] + f64::from(edges[1]),
            ];
            origins.push((origin, scrolled));
            // Rune rounds intrinsic text advances up to the next 1/64 pixel,
            // allowing a thousandth of a pixel for measurement noise.
            let width = if nodes[i].kind == Kind::Text && nodes[i].style.width == Size::Auto {
                ((r.w - 0.001) * 64.).ceil().max(0.) / 64.
            } else {
                r.w
            };
            for (k, size) in [width, r.h].into_iter().enumerate() {
                let extent = edges[k + 2] - edges[k];
                [edges[k], edges[k + 2]] = painted_edges(origin[k] as f32, extent, size, scale);
            }
            slot.unseen = None;
            if scrolled {
                // Snap in content space before translating the entire column.
                let (lo, hi) = self.scroll.retained;
                // Two pixels for paint coverage, plus two for spatial culling.
                let outside = edges[3] < lo - 4. || edges[1] > hi + 4.;
                edges[1] += self.scroll.raw;
                edges[3] += self.scroll.raw;
                if outside {
                    slot.unseen = Some((edges[1], edges[3]));
                }
            }
            let [x, y, right, bottom] = edges;
            let rect = Rect::new(x, y, (right - x).max(0.), (bottom - y).max(0.));
            if nodes[i].style.clip && !settle && rect != r {
                let rest = [r.x, r.y, r.x + r.w, r.y + r.h].map(|v| (v * 64.).round() / 64.);
                let glide = match self.clips.remove(&i) {
                    Some(g) if g.rest == rest => g,
                    old => ClipGlide {
                        rest,
                        span: std::array::from_fn(|k| edges[k] - rest[k]),
                        from: old.map_or_else(
                            || edges.map(|v| (v + 0.5).floor() - v),
                            |g| g.correction(edges),
                        ),
                    },
                };
                let [l, t, u, b] = glide.correction(edges);
                clips.push((
                    i,
                    Rect::new(
                        x + l,
                        y + t,
                        (right + u - x - l).max(0.),
                        (bottom + b - y - t).max(0.),
                    ),
                ));
                self.clips.insert(i, glide);
            } else if !self.clips.is_empty() {
                self.clips.remove(&i);
            }
            if (rect != r || !shifts.is_empty()) && rects.is_empty() {
                rects.reserve(nodes.len());
                rects.extend(layout[..i].iter().map(|node| node.rect));
            }
            if rect != r || !rects.is_empty() || !shifts.is_empty() {
                rects.push(rect);
            }
        }
        if let Some(port) = viewport {
            // A child can overflow an otherwise unseen row. Preserve motion
            // up its entire path if any descendant reached the paint band.
            for i in (port + 1..nodes.len()).rev() {
                if origins[i].1 && self.slots[i].unseen.is_none() {
                    self.slots[nodes[i].parent as usize].unseen = None;
                }
            }
        } else {
            self.scroll = ScrollGlide::default();
        }
        self.now = if self.running { end } else { 0. };
        if self.clips.is_empty() {
            self.clips = HashMap::new();
        }
        Pose((!rects.is_empty()).then(|| {
            Rc::new(Projection {
                rects,
                clips,
                shifts,
                snapped: matches!(self.scroll.phase, ScrollPhase::Rest),
            })
        }))
    }
}

/// Only layouts that differ from the host's targets need a snapshot. The
/// last successful one can still receive input after a failed rebuild.
#[derive(Clone, Default)]
pub(super) struct Pose(Option<Rc<Projection>>);

struct Projection {
    rects: Vec<Rect>,
    clips: Vec<(usize, Rect)>,
    shifts: Vec<f32>,
    snapped: bool,
}

pub(super) enum Geometry {
    Logical,
    Paint,
    Hit,
}

impl Pose {
    pub fn logical(&self, index: usize, rect: Rect) -> Rect {
        self.0.as_ref().map_or(rect, |p| p.rects[index])
    }

    pub fn apply<R>(
        &self,
        frame: Frame<'_>,
        geometry: Geometry,
        use_frame: impl FnOnce(Frame<'_>) -> R,
    ) -> R {
        let Some(projection) = &self.0 else {
            return use_frame(frame);
        };
        let mut nodes = frame.layout.nodes.to_vec();
        // The hit rectangle is not a raster mask. Leave Inuit's clip and
        // corner coverage together when rebuilding drawing records.
        let mut clips = matches!(geometry, Geometry::Hit)
            .then_some(&projection.clips)
            .into_iter()
            .flatten()
            .peekable();
        for (i, node) in frame.screen.nodes.iter().enumerate() {
            let clip = nodes[node.parent as usize].clip;
            let laid = &mut nodes[i];
            let mut rect = projection.rects[i];
            let shift = match geometry {
                Geometry::Logical => 0.,
                _ => projection.shifts.get(i).copied().unwrap_or(0.),
            };
            rect.y += shift;
            // Once the translation lands on the grid, Rune paints filled
            // boxes on whole pixels but still tests their exact edges.
            if matches!(geometry, Geometry::Paint)
                && projection.snapped
                && shift != 0.
                && node.style.background.is_some()
            {
                let bottom = (rect.bottom() + 0.5).floor();
                rect.y = (rect.y + 0.5).floor();
                rect.h = bottom - rect.y;
            }
            laid.text_origin.0 += rect.x - laid.rect.x;
            laid.text_origin.1 += rect.y - laid.rect.y;
            laid.rect = rect;
            laid.clip = if node.style.clip {
                let mask = clips
                    .next_if(|(at, _)| *at == i)
                    .map_or(rect, |(_, r)| Rect {
                        y: r.y + shift,
                        ..*r
                    });
                inuit_layout::clipped(clip, mask)
            } else {
                clip
            };
        }
        let mut frame = frame;
        frame.layout.nodes = &nodes;
        use_frame(frame)
    }

    pub fn paint<R>(
        &self,
        frame: Frame<'_>,
        painter: &mut Painter,
        running: bool,
        use_frame: impl FnOnce(Frame<'_>) -> R,
    ) -> Result<R, String> {
        // A branch whose children aren't stored immediately after it must
        // paint before its next sibling, even when no outline is visible.
        let reorder = frame
            .screen
            .nodes
            .iter()
            .enumerate()
            .any(|(i, node)| node.child_count != 0 && node.first_child as usize != i + 1);
        if self.0.is_none() && painter.focus.is_none() && !reorder {
            if !running {
                painter.room = Vec::new();
                painter.rebuild();
            }
            return Ok(use_frame(frame));
        }
        self.apply(frame, Geometry::Paint, |frame| {
            painter.paint(frame, running, reorder, use_frame)
        })
    }
}

// Host records are already culled at their destinations. Ask Inuit to emit
// the projected scene, keeping a settled copy only if its records differ.
pub(super) struct Painter {
    pub focus: Option<(u32, u32)>,
    room: Vec<u8>,
    saved: Option<Box<[DrawRecord]>>,
    ink: Ink,
}

struct Ink {
    font: &'static [u8],
    base: u32,
    revision: u64,
    glyphs: HashMap<GlyphKey, Glyph>,
    local: Vec<Tile>,
}

// One family, the default axes and whole-pixel pens. As in Inuit's Atlas,
// the first exact size to visit a sixteenth-pixel bucket fixes its coverage.
type GlyphKey = (u16, u16, u16);

enum Glyph {
    Shared(AtlasMask),
    Projected { first: f32, slot: u32 },
}

// Only the rectangle lies within a 1024-pixel atlas page. The page number
// and the distances from the pen keep their full range.
struct AtlasMask {
    page: u32,
    rect: [u16; 4],
    left: i32,
    top: i32,
}

impl AtlasMask {
    fn pack(mask: GlyphMask) -> Self {
        Self {
            page: mask.page,
            rect: [mask.x, mask.y, mask.width, mask.height]
                .map(|n| u16::try_from(n).expect("1024-pixel glyph page")),
            left: mask.left,
            top: mask.top,
        }
    }

    fn unpack(&self) -> GlyphMask {
        let [x, y, width, height] = self.rect.map(u32::from);
        GlyphMask {
            page: self.page,
            x,
            y,
            width,
            height,
            left: self.left,
            top: self.top,
        }
    }
}

struct Tile {
    key: GlyphKey,
    mask: GlyphMask,
    pixels: Box<[u8]>,
    mark: u64,
    visible: bool,
}

struct Masks<'a> {
    ink: &'a mut Ink,
    face: OnceCell<Face<'static>>,
}

impl<'a> MaskSource<'a> for Masks<'_> {
    fn placed_mask(
        &mut self,
        placed: &Placed,
        px: f32,
        weight: u16,
        family: Family,
        scratch: &mut Scratch<'a>,
    ) -> Result<GlyphMask, Full> {
        // Like the single-font projection atlas, refuse an unregistered face.
        if placed.fallback != 0 {
            return Err(Full { needed: 0 });
        }
        self.mask(placed.glyph, px, weight, family, scratch)
    }

    fn mask(
        &mut self,
        id: u16,
        px: f32,
        weight: u16,
        family: Family,
        scratch: &mut Scratch<'a>,
    ) -> Result<GlyphMask, Full> {
        let ink = &mut self.ink;
        let key = (id, weight, (px * 16. + 0.5) as u16);
        let entry = ink.glyphs.get_mut(&key);
        let first = match entry.as_deref() {
            Some(Glyph::Shared(mask)) => return Ok(mask.unpack()),
            Some(&Glyph::Projected { first, slot }) => {
                // A rebuild discards the old tiles, not their size history.
                if let Some(page) = ink.local.get(slot as usize).filter(|p| p.key == key) {
                    return Ok(GlyphMask {
                        page: ink.base + slot,
                        ..page.mask
                    });
                }
                first
            }
            None => px,
        };
        let mut tmp = scratch.temporary();
        let face = self
            .face
            .get_or_init(|| Face::new(ink.font, 0, 400).expect("cannot load Geist"));
        let mut source = ScratchMasks::new(face, &mut tmp)?;
        let mut mask = source.mask(id, first, weight, family, &mut tmp)?;
        if mask.is_empty() {
            ink.glyphs.insert(key, Glyph::Shared(AtlasMask::pack(mask)));
            return Ok(mask);
        }
        // Keep the host atlas's refusal boundary for a clipped destination.
        if mask.width > 1024 || mask.height > 1024 {
            return Err(Full {
                needed: mask.width as usize * mask.height as usize,
            });
        }
        let slot = ink.local.len() as u32;
        // Reopening a clip must not grow a full table for an existing key.
        if let Some(glyph) = entry {
            *glyph = Glyph::Projected { first, slot };
        } else {
            ink.glyphs.insert(key, Glyph::Projected { first, slot });
        }
        mask.page = ink.base + slot;
        ink.revision += 1;
        ink.local.push(Tile {
            key,
            mask,
            pixels: source.pages()[0].pixels.into(),
            mark: ink.revision,
            visible: false,
        });
        Ok(mask)
    }
}

impl Ink {
    // A clip can change which letters survive culling. Draw order is only
    // a hint: share a host mask only after checking every row of coverage.
    // This host never changes fonts, so packed glyphs don't move.
    fn share(
        &mut self,
        frame: &Frame<'_>,
        records: &mut [DrawRecord],
        ordered: Option<&mut [DrawRecord]>,
    ) {
        if self.local.is_empty() {
            return;
        }
        for page in &mut self.local {
            page.visible = false;
        }
        let mut host = frame.records.iter().filter(|r| r.operation() == op::BLIT);
        for draw in records.iter().filter(|r| r.operation() == op::BLIT) {
            let original = host.next();
            let Some(slot) = draw.extra.checked_sub(self.base) else {
                continue;
            };
            let page = &mut self.local[slot as usize];
            let Some(original) = original else {
                continue;
            };
            let mut mask = page.mask;
            let glyph = self.glyphs.get_mut(&page.key).unwrap();
            let [u, v, w, h] = original.detail.map(|v| v as usize);
            if matches!(glyph, Glyph::Shared(_))
                || (w, h) != (mask.width as usize, mask.height as usize)
            {
                continue;
            }
            let packed = &frame.pages[original.extra as usize];
            if page.pixels.chunks_exact(w).enumerate().all(|(i, row)| {
                let start = (v + i) * packed.width as usize + u;
                row == &packed.pixels[start..start + w]
            }) {
                mask.page = original.extra;
                mask.x = u as u32;
                mask.y = v as u32;
                *glyph = Glyph::Shared(AtlasMask::pack(mask));
                // The slot still remaps earlier draws, but its copy is redundant.
                page.pixels = Box::default();
            }
        }
        // Compare in host order, but only the final paint order tells us
        // which glyphs survive occlusion, including newly exposed letters.
        let records = ordered.unwrap_or(records);
        for draw in records.iter().filter(|r| r.operation() == op::BLIT) {
            if let Some(slot) = draw.extra.checked_sub(self.base) {
                self.local[slot as usize].visible = true;
            }
        }
        // Assign pages only to the visible misses. Multiple draws of the
        // same glyph, even ones before the match, use the same mask.
        let mut next = self.base;
        for page in &mut self.local {
            if let Glyph::Shared(mask) = &self.glyphs[&page.key] {
                page.mask = mask.unpack();
                page.visible = false;
            } else if page.visible {
                page.mask.page = next;
                next += 1;
            }
        }
        for draw in records.iter_mut().filter(|r| r.operation() == op::BLIT) {
            let Some(slot) = draw.extra.checked_sub(self.base) else {
                continue;
            };
            let mask = self.local[slot as usize].mask;
            draw.extra = mask.page;
            draw.detail[0] = mask.x as f32;
            draw.detail[1] = mask.y as f32;
        }
    }

    fn scene<'a>(&'a self, mut frame: Frame<'a>, records: &'a [DrawRecord]) -> Frame<'a> {
        frame.records = records;
        if !self.local.is_empty() {
            // Input can add host pages between paints. Keep the page numbers
            // referenced by the saved draw and distinguish tiles by mark.
            frame.pages.truncate(self.base as usize);
            frame.marks.truncate(self.base as usize);
            for p in self.local.iter().filter(|p| p.visible) {
                frame.pages.push(MaskPage {
                    width: p.mask.width,
                    height: p.mask.height,
                    pixels: &p.pixels,
                });
                frame.marks.push(p.mark);
            }
        }
        frame
    }
}

struct NoImages;
impl inuit_scene::ImageSource for NoImages {
    fn image(&mut self, _: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

impl Painter {
    pub fn new(font: &'static [u8]) -> Self {
        Self {
            focus: None,
            room: Vec::new(),
            saved: None,
            ink: Ink {
                font,
                base: 0,
                // The host and the projection can use the same texture slot.
                revision: 1 << 63,
                glyphs: HashMap::new(),
                local: Vec::new(),
            },
        }
    }

    pub fn rebuild(&mut self) {
        self.ink.local = Vec::new();
        self.saved = None;
    }

    pub fn replay<'a>(&'a self, frame: Frame<'a>) -> Frame<'a> {
        match &self.saved {
            Some(records) => self.ink.scene(frame, records),
            None => frame,
        }
    }

    fn paint<R>(
        &mut self,
        frame: Frame<'_>,
        running: bool,
        reorder: bool,
        use_frame: impl FnOnce(Frame<'_>) -> R,
    ) -> Result<R, String> {
        let ring = self.focus.and_then(|(preorder, color)| {
            let nodes = frame.screen.nodes;
            let (i, _) = inuit_layout::paint_order(nodes, true).nth(preorder as usize)?;
            let rect = frame.layout.nodes[i].rect;
            if rect.is_empty() {
                return None;
            }
            // A scroll viewport clips its contents, not its own outline.
            let mut parent = nodes[i].parent as usize;
            let clip = frame.layout.nodes[parent].clip.unwrap_or(Rect::new(
                0.,
                0.,
                frame.layout.width,
                frame.layout.height,
            ));
            let width = (3. * frame.screen.scale + 1. / 64.).floor().max(1.);
            let outer = rect.inflated(width, width);
            outer.intersect(clip)?;
            let mut draw = DrawRecord::fill(
                [outer.x, outer.y, outer.w, outer.h],
                [clip.x, clip.y, clip.w, clip.h],
                0,
            );
            draw.border = width;
            draw.extra = color;
            let radius = nodes[i].style.corner_radius;
            if radius > 0. {
                draw.detail = [radius + width; 4];
            }
            while parent != 0 {
                if inuit_scene::clip_radii(&nodes[parent]).is_some() {
                    let index = nodes[..=parent]
                        .iter()
                        .filter(|n| n.child_count != 0 && inuit_scene::clip_radii(n).is_some())
                        .count();
                    draw.op |= (index as u32) << 8;
                    break;
                }
                parent = nodes[parent].parent as usize;
            }
            Some((i, draw))
        });
        let mut starts = if reorder || ring.is_some() {
            vec![0; frame.screen.nodes.len()]
        } else {
            Vec::new()
        };
        self.ink.base = frame.pages.len() as u32;
        let mut masks = Masks {
            ink: &mut self.ink,
            face: OnceCell::new(),
        };
        loop {
            let mut scratch = Scratch::new(&mut self.room);
            let mut decorated = None;
            let records =
                inuit_scene::viewport_record_buffer(&frame.screen, &frame.layout, &mut scratch)
                    .and_then(|out| {
                        let n = inuit_scene::build_viewport_cached(
                            &frame.screen,
                            &frame.layout,
                            &mut masks,
                            &mut NoImages,
                            &mut scratch,
                            out,
                            &[],
                            &mut starts,
                            |starts, draws| {
                                if starts.is_empty() {
                                    return;
                                }
                                // Storage-order culling can discard a later sibling under
                                // an overflowing child. Replay the original runs first.
                                debug_assert!(frame.layout.paint_indices.is_empty());
                                let mut ordered =
                                    Vec::with_capacity(draws.len() + usize::from(ring.is_some()));
                                for (j, _) in inuit_layout::paint_order(frame.screen.nodes, true) {
                                    let end = starts.get(j + 1).copied().unwrap_or(draws.len());
                                    ordered.extend_from_slice(&draws[starts[j]..end]);
                                    if let Some((i, draw)) = ring
                                        && i == j
                                    {
                                        ordered.push(draw);
                                    }
                                }
                                let kept = inuit_scene::compact(&mut ordered, &mut []);
                                ordered.truncate(kept);
                                decorated = Some(ordered);
                            },
                        )?;
                        Ok(&mut out[..n])
                    });
            match records {
                Ok(records) => {
                    if let Some(ordered) = &mut decorated {
                        ordered.extend_from_slice(inuit_scene::split_effects(records).1);
                    }
                    self.ink.share(&frame, records, decorated.as_deref_mut());
                    let draws = decorated.as_deref().unwrap_or(records);
                    let changed = !running && decorated.is_none() && frame.records != draws;
                    let output = use_frame(self.ink.scene(frame, draws));
                    self.saved = None;
                    if !running {
                        self.saved = decorated
                            .map(Vec::into_boxed_slice)
                            .or_else(|| changed.then(|| Box::from(&*records)));
                        self.room = Vec::new();
                        self.ink.local.retain(|p| p.visible);
                        self.ink.local.shrink_to_fit();
                    }
                    return Ok(output);
                }
                Err(full) => {
                    let limit = super::runtime::MAX_LAYOUT_ROOM;
                    let room = full.needed.max(self.room.len() * 2).max(4096).min(limit);
                    if full.needed > limit
                        || room <= self.room.len()
                        || self.room.try_reserve_exact(room - self.room.len()).is_err()
                    {
                        return Err(inuit::FrameError::Full(full).to_string());
                    }
                    self.room.resize(room, 0);
                }
            }
        }
    }
}
