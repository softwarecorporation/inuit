//! Offsets live in points, so moving the panel between displays keeps its place.
use crate::{Frame, reader::Readers, tap_line};
use inuit_core::tree::{Axis, Kind};
use serde_json::{Value, json};
use std::collections::HashMap;

#[cfg(test)]
thread_local! {
    /// How many nodes `clamp` has looked at, for the test that it walks the
    /// nodes once.
    static CLAMPED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many times `resolve` has lowered a template, for the test that a
    /// screen resolves each group of classes once.
    pub(super) static RESOLVED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Default)]
pub(super) struct Pointer {
    position: Option<(f32, f32)>,
    /// The pointer is a finger that scrolled. A finger is no pointer: it marks
    /// no row as hovered until a pointer says where it is.
    finger: bool,
    pub pointing_hand: bool,
    offsets: HashMap<String, f32>,
    hover: Option<(String, String)>,
    // A loop path names a position. Its reader action must still be there.
    down: Option<(String, String, Option<u64>)>,
    pressed: Option<(String, String)>,
    styles: HashMap<String, Value>,
}

fn ancestors(frame: &Frame<'_>, start: u32) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(start as usize), |&i| {
        let parent = frame.screen.nodes[i].parent as usize;
        (parent != i).then_some(parent)
    })
}

impl Frame<'_> {
    /// Return the topmost node inside the viewport and all its ancestor clips.
    pub fn hit(&self, x: f32, y: f32) -> Option<u32> {
        inuit_scene::hit(&self.screen, &self.layout, x, y)
    }

    /// The centre used by a scripted press, in screen pixels.
    pub fn key_center(&self, key: &str) -> Result<[f32; 2], String> {
        let index = self.screen.find(key).ok_or_else(|| format!("no node has the key `{key}`"))? as usize;
        let parent = self.screen.nodes[index].parent as usize;
        if self.screen.nodes[parent].is_mesh() {
            // A projected centroid can lie behind another face. Only a visible
            // pixel that still reaches the requested object can receive a tap.
            let (draws, table) = inuit_scene::split_effects(self.records);
            let first = self.screen.nodes[parent].first_child;
            if let Some(draw) = draws.iter().find(|d| d.operation() == inuit_scene::op::MESH
                && table[d.color as usize].detail[1].to_bits() == first)
                && let Some(map) = inuit_scene::mapping(&self.screen, &self.layout, parent)
                && let Some(r) = inuit_scene::projected_rect(&self.screen, &self.layout, parent, self.layout.nodes[parent].rect) {
                for y in r.y as u32..r.bottom().ceil() as u32 {
                    for x in r.x as u32..r.right().ceil() as u32 {
                        let (x, y) = (x as f32 + 0.5, y as f32 + 0.5);
                        let [u, v] = map.point(x, y);
                        if inuit_scene::mesh::sample(draw, table, u, v).is_some_and(|(id, _)| id == index as u32)
                            && self.hit(x, y) == Some(index as u32) { return Ok([x, y]); }
                    }
                }
            }
            return Err(format!("the object `{key}` has no visible sample"));
        }
        let rect = self.layout.nodes[index].rect;
        let forward = inuit_scene::mapping(&self.screen, &self.layout, index)
            .and_then(|map| map.inverse()).ok_or_else(|| format!("the node `{key}` is collapsed"))?;
        Ok(forward.point(rect.x + rect.w / 2., rect.y + rect.h / 2.))
    }
}

pub(super) fn utilities(node: &inuit_core::Node<'_>, prefix: &str) -> Option<(String, String)> {
    let classes = node.classes.iter().filter_map(|c| c.str()?.strip_prefix(prefix))
        .collect::<Vec<_>>().join(" ");
    (!classes.is_empty()).then(|| (node.path.to_owned(), classes))
}

fn target<'a>(frame: &'a Frame<'_>, ids: &Readers, point: Option<(f32, f32)>) -> Option<(&'a str, &'a str, Option<u64>)> {
    let (x, y) = point?;
    let hit = frame.hit(x, y)?;
    if let Some(link) = frame.link_at(hit, x, y) {
        let index = hit as usize;
        let id = ids.id(index, 0).and_then(|_| {
            let part = frame.reading_groups(index)?.position(|(_, group, _)| group[0].link == Some(link))?;
            ids.id(index, part)
        });
        return Some((link.path, link.event, id));
    }
    let index = if let Some(index) = frame.screen.pressable(hit) {
        index as usize
    } else {
        // Inputs and buttons without an event still report a held pointer.
        if ancestors(frame, hit).any(|i| frame.screen.nodes[i].disabled) { return None; }
        ancestors(frame, hit).find(|&i| matches!(frame.screen.nodes[i].kind, Kind::Button | Kind::Input))?
    };
    let node = &frame.screen.nodes[index];
    Some((node.path, node.event, ids.id(index, 0)))
}

pub(super) fn disabled(frame: &Frame<'_>, x: f32, y: f32) -> bool {
    frame.hit(x, y).is_some_and(|hit| ancestors(frame, hit).any(|i| frame.screen.nodes[i].disabled))
}

pub(super) fn resolve(classes: &str) -> Result<Value, String> {
    #[cfg(test)]
    RESOLVED.with(|count| count.set(count.get() + 1));
    let ir = inuit_crepus::lower(&format!("div {classes}\n  spacer\n"), &json!({}))
        .map_err(|e| e.to_string())?;
    let mut ir: Value = serde_json::from_str(&ir).map_err(|e| e.to_string())?;
    Ok(ir["root"][0]["style"].take())
}

/// The style of a group of utility classes, which a screen resolves the first
/// time it asks for them and then keeps.
pub(super) fn style(styles: &mut HashMap<String, Value>, classes: &str) -> Result<Value, String> {
    if !styles.contains_key(classes) {
        styles.insert(classes.to_owned(), resolve(classes)?);
    }
    Ok(styles[classes].clone())
}

impl Pointer {
    pub fn bind(&self, context: &mut Value) {
        if !context["inuit"].is_object() {
            context["inuit"] = json!({});
        }
        if !self.offsets.is_empty() {
            let scroll = &mut context["inuit"]["scroll"];
            if let Some(map) = scroll.as_object_mut() {
                map.extend(self.offsets.iter().map(|(path, offset)| (path.clone(), json!(offset))));
            } else {
                *scroll = json!(self.offsets);
            }
        }
        if let Some((path, ..)) = &self.down {
            context["inuit"]["pressPath"] = json!(path);
        }
        for (name, state) in [("hover", &self.hover), ("pressed", &self.pressed)] {
            if let Some((path, classes)) = state {
                context["inuit"][name] = json!({(path): self.styles[classes]});
            }
        }
    }

    pub fn down(&mut self, frame: &Frame<'_>, ids: &Readers, x: f32, y: f32, scale: f32) {
        self.finger = false;
        self.position = Some((x / scale, y / scale));
        self.down = target(frame, ids, Some((x, y))).map(|(path, event, id)| (path.to_owned(), event.to_owned(), id));
    }

    pub fn unbound(&self) -> bool {
        self.down.is_none() && self.hover.is_none() && self.pressed.is_none() && self.offsets.is_empty()
    }

    /// A plain button needs only its published identity until the next input.
    pub fn hovered_row(&self, frame: &Frame<'_>, ids: &Readers, scale: f32) -> Option<(usize, u64)> {
        if !self.pointing_hand { return None; }
        let (x, y) = self.position?;
        let (x, y) = (x * scale, y * scale);
        let hit = frame.hit(x, y)?;
        if frame.link_at(hit, x, y).is_some() { return None; }
        let index = frame.screen.pressable(hit)? as usize;
        let node = &frame.screen.nodes[index];
        if node.kind != Kind::Button || !node.inline.is_empty() || utilities(node, "active:").is_some()
            || frame.screen.nodes[..index].iter().any(|other| other.path == node.path) { return None; }
        Some((index, ids.id(index, 0)?))
    }

    pub fn press_hovered(&mut self, x: f32, y: f32, scale: f32, path: &str, event: &str, id: u64) -> bool {
        // A fractional scale can move a point across an edge on the round trip.
        if self.position != Some((x / scale, y / scale)) || (x / scale * scale, y / scale * scale) != (x, y) {
            return false;
        }
        self.down = Some((path.into(), event.into(), Some(id)));
        true
    }

    pub fn up(&mut self, frame: &Frame<'_>, ids: &Readers, x: f32, y: f32, scale: f32) -> bool {
        // A finger that scrolled lifts over no row. A mouse that releases
        // hovers where it is.
        self.track(frame, ids, (!self.finger).then_some((x, y)), scale);
        self.down.take().is_some_and(|(_, event, _)| !event.is_empty())
    }

    pub fn track(&mut self, frame: &Frame<'_>, ids: &Readers, point: Option<(f32, f32)>, scale: f32) {
        if point.is_some() {
            self.finger = false;
        }
        self.position = point.map(|(x, y)| (x / scale, y / scale));
        if let Some((path, event, id)) = &self.down {
            if target(frame, ids, point) != Some((path.as_str(), event.as_str(), *id)) {
                self.down = None;
            }
        }
    }

    fn hover_at(frame: &Frame<'_>, point: Option<(f32, f32)>) -> (bool, Option<(String, String)>) {
        let Some((x, y)) = point else { return (false, None) };
        let Some(hit) = frame.hit(x, y) else { return (false, None) };
        let hand = frame.link_at(hit, x, y).is_some() || frame.screen.pressable(hit).is_some();
        let hover = ancestors(frame, hit).take_while(|&i| !frame.screen.nodes[i].disabled)
            .find_map(|i| utilities(&frame.screen.nodes[i], "hover:"));
        (hand, hover)
    }

    /// Clearing pressPath can move a button even without hover utilities.
    pub fn release_settled(&self, frame: &Frame<'_>, scale: f32) -> bool {
        let point = self.position.map(|(x, y)| (x * scale, y * scale));
        self.down.is_none() && self.pressed.is_none() && self.hover.is_none()
            && Self::hover_at(frame, point) == (self.pointing_hand, None)
    }

    /// Re-hit the stationary pointer after scrolling or replacing rows.
    pub fn hover(&mut self, frame: &Frame<'_>, ids: &Readers, scale: f32) -> Result<bool, String> {
        let point = self.position.map(|(x, y)| (x * scale, y * scale));
        self.track(frame, ids, point, scale);
        let (hand, next) = Self::hover_at(frame, point);
        self.pointing_hand = hand;
        let held = self.down.as_ref().and_then(|(path, ..)| frame.screen.nodes.iter().find(|n| n.path == path));
        let pressed = held.and_then(|n| utilities(n, "active:"));
        if self.hover == next && self.pressed == pressed {
            let drawn = frame.screen.nodes.iter().find(|n| n.pressed).map(|n| n.path);
            return Ok(drawn != held.map(|n| n.path));
        }
        // Native preserves pseudo-classes but skips their effects, so the
        // underlying utilities are resolved with its normal style rules once.
        for (_, classes) in next.iter().chain(&pressed) {
            style(&mut self.styles, classes)?;
        }
        self.hover = next;
        self.pressed = pressed;
        Ok(true)
    }

    /// Report changes to the offsets bound before layout. An explicit return
    /// to the top overrides a positive seed; a clamp to zero releases the path.
    pub fn clamp(&mut self, frame: &Frame<'_>, seeds: &Value) -> bool {
        if self.offsets.is_empty() {
            return false;
        }
        let mut changed = false;
        let mut kept = HashMap::with_capacity(self.offsets.len());
        for (node, laid) in frame.screen.nodes.iter().zip(frame.layout.nodes.iter()) {
            #[cfg(test)]
            CLAMPED.with(|visited| visited.set(visited.get() + 1));
            if matches!(node.kind, Kind::Scroll | Kind::List)
                && let Some(&requested) = self.offsets.get(node.path)
            {
                let offset = laid.scroll / frame.screen.scale;
                if offset > 0.0 || (requested == 0.0 && seeds[node.path].as_f64().is_some_and(|y| y > 0.0)) {
                    changed |= offset != requested;
                    kept.insert(node.path.to_owned(), offset);
                }
            }
        }
        changed |= kept.len() != self.offsets.len();
        self.offsets = kept;
        changed
    }

    pub fn wheel(
        &mut self,
        frame: &Frame<'_>,
        ids: &Readers,
        scale: f32,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    ) -> bool {
        self.track(frame, ids, Some((x, y)), scale);
        self.scroll(frame, scale, x, y, dx, dy)
    }

    /// Scrolls as a wheel does where a finger dragged. A finger is no pointer:
    /// no row is marked as hovered where it is, a row that was hovered no
    /// longer is, and the press the finger began ends without a tap, as a drag
    /// that scrolls a list is no tap.
    pub fn finger_scroll(
        &mut self,
        frame: &Frame<'_>,
        scale: f32,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    ) -> bool {
        self.finger = true;
        self.position = None;
        self.down = None;
        self.scroll(frame, scale, x, y, dx, dy)
    }

    /// Moves the content of the first scrollable node under a point.
    fn scroll(
        &mut self,
        frame: &Frame<'_>,
        scale: f32,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    ) -> bool {
        let Some(hit) = frame.hit(x, y) else {
            return false;
        };
        for i in ancestors(frame, hit) {
            let node = &frame.screen.nodes[i];
            let laid = &frame.layout.nodes[i];
            if laid.scroll_max == 0.0 {
                continue;
            }
            // Movement is a vector in points, not a position in pixels.
            let Some(map) = inuit_scene::mapping(&frame.screen, &frame.layout, i) else { continue };
            let [a, b, c, d] = map.linear;
            let delta = if node.axis == Axis::Row { a * dx + b * dy } else { c * dx + d * dy };
            // Earlier deltas in this batch may already have moved the viewport.
            let old = self.offsets.get(node.path).copied().unwrap_or(laid.scroll / scale);
            let new = (old + delta).clamp(0.0, laid.scroll_max / scale);
            if new != old {
                self.offsets.insert(node.path.to_owned(), new);
                return true;
            }
        }
        false
    }

    pub fn reveal(&mut self, frame: &Frame<'_>, scale: f32, key: &str) -> bool {
        let Some(index) = frame.screen.find(key) else {
            return false;
        };
        self.reveal_rect(frame, scale, index, frame.layout.nodes[index as usize].rect, 0.0)
    }

    pub fn reveal_focus(&mut self, frame: &Frame<'_>, scale: f32, index: u32, link_end: Option<usize>) {
        let mut bounds = crate::links::Bounds::default();
        let target = frame.reading_parts(index as usize, &mut bounds)
            .and_then(|mut parts| parts.find(|part| Some(part.end) == link_end))
            .map(|part| part.rect)
            .unwrap_or(frame.layout.nodes[index as usize].rect);
        self.reveal_rect(frame, scale, index, target, inuit_scene::FOCUS_WIDTH);
    }

    pub(super) fn reveal_rect(&mut self, frame: &Frame<'_>, scale: f32, index: u32, target: inuit_core::math::Rect, margin: f32) -> bool {
        let Some(mut space) = inuit_scene::mapping(&frame.screen, &frame.layout, index as usize) else { return false };
        let margin = margin * scale;
        let (left, right) = (target.x - margin, target.right() + margin);
        let (top, bottom) = (target.y - margin, target.bottom() + margin);
        let mut corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
        let mut changed = false;
        for i in ancestors(frame, index).skip(1) {
            let node = &frame.screen.nodes[i];
            if !matches!(node.kind, Kind::Scroll | Kind::List) {
                continue;
            }
            let laid = &frame.layout.nodes[i];
            let rect = laid.rect;
            // Keep the actual corners between scrollers. Bounding in screen
            // space first would inflate the target when both turn together.
            let Some(map) = inuit_scene::mapping(&frame.screen, &frame.layout, i) else { break };
            if map != space {
                let Some(forward) = space.inverse() else { break };
                for point in &mut corners {
                    let [x, y] = forward.point(point[0], point[1]);
                    *point = map.point(x, y);
                }
                space = map;
            }
            let (axis, origin, room) = if node.axis == Axis::Row { (0, rect.x, rect.w) } else { (1, rect.y, rect.h) };
            let positions = corners.map(|point| point[axis]);
            let first = positions.into_iter().fold(f32::INFINITY, f32::min);
            let last = positions.into_iter().fold(f32::NEG_INFINITY, f32::max);
            let (start, length) = (first - origin, last - first);
            let delta = if start < 0.0 || length > room {
                start
            } else {
                (start + length - room).max(0.0)
            };
            let offset = (laid.scroll + delta).clamp(0.0, laid.scroll_max);
            if offset != laid.scroll {
                self.offsets.insert(node.path.to_owned(), offset / scale);
                changed = true;
                for point in &mut corners {
                    point[axis] -= offset - laid.scroll;
                }
            }
        }
        changed
    }
}

/// State retained across the pointer steps of one headless script.
#[derive(Default)]
pub struct PressScript(Pointer);

impl PressScript {
    /// Returns false for a step owned by another handler. Repaint with the
    /// updated context after a handled step, even if it emitted no event.
    pub fn replay(&mut self, frame: &Frame<'_>, step: &Value, context: &mut Value, mut emit: impl FnMut(Value)) -> Result<bool, String> {
        let down = step.get("press-down");
        let Some(key) = down.or_else(|| step.get("press-up")) else { return Ok(false) };
        let key = key.as_str().ok_or("a pointer step needs a key")?;
        let [x, y] = frame.key_center(key)?;
        let scale = frame.screen.scale;
        // Scripts address keys directly and have no live reader tree.
        let ids = Readers::default();
        if down.is_some() {
            self.0.down(frame, &ids, x, y, scale);
        } else if self.0.up(frame, &ids, x, y, scale) {
            emit(tap_line(frame, x, y, Value::Null));
        }
        self.0.hover(frame, &ids, scale)?;
        if let Some(state) = context["inuit"].as_object_mut() {
            state.remove("hover");
            state.remove("pressed");
            state.remove("pressPath");
        }
        self.0.bind(context);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn taps_and_scrolling_follow_both_arcs_after_the_rows_move() {
        let mut host = crate::Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
        let ir = include_bytes!("../../../examples/effects/rounded.v7.json");
        let context = include_bytes!("../../../examples/effects/scrolled.json");
        let frame = host.frame(ir, context, 160., 140., 1.).unwrap();
        let tap = |x, y| tap_line(&frame, x, y, Value::Null)["event"].clone();
        assert_eq!(tap(5.5, 5.5), "behind"); // Inside the scroll arc, outside the card.
        assert_eq!(tap(99.5, 1.5), "behind"); // Outside the scroll arc, inside the card.
        assert_eq!(tap(40.5, 39.5), "first");
        assert_eq!(tap(40.5, 40.5), "second");
        assert_eq!(tap(40.5, 110.5), Value::Null);
        let mut pointer = Pointer::default();
        assert!(!pointer.scroll(&frame, 1., 5.5, 5.5, 0., 10.));
        assert!(pointer.scroll(&frame, 1., 40.5, 40.5, 0., 10.));
    }

    #[test]
    fn clamping_the_scroll_offsets_walks_the_nodes_once() {
        let template = "div\n  scroll #first h-[40px] w-full\n    for row in {rows}\n      span h-10\n        \"{row}\"\n  scroll #second h-[40px] w-full\n    for row in {rows}\n      span h-10\n        \"{row}\"\n  scroll #third h-[40px] w-full\n    for row in {rows}\n      span h-10\n        \"{row}\"\n";
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut host = crate::Host::new(font.to_vec(), 0).unwrap();
        let ir = inuit_crepus::lower_for_inuit(template).unwrap();
        let context = json!({ "rows": ["a", "b", "c", "d"], "inuit": { "scroll": { "screen/#0/first": 30.0 } } });
        let bound = context.to_string();
        let frame = host.frame(ir.as_bytes(), bound.as_bytes(), 200.0, 300.0, 1.0).unwrap();
        let mut pointer = Pointer::default();
        for key in ["first", "second", "third", "missing"] {
            if let Some(index) = frame.screen.find(key) {
                pointer.offsets.insert(frame.screen.nodes[index as usize].path.to_owned(), 30.0);
            }
        }
        pointer.offsets.insert("screen/#0/gone".to_owned(), 30.0);
        let (offsets, nodes) = (pointer.offsets.len(), frame.screen.nodes.len());
        CLAMPED.with(|visited| visited.set(0));
        pointer.clamp(&frame, &Value::Null);
        assert!(offsets >= 4 && nodes > offsets, "{offsets} offsets among {nodes} nodes");
        let visited = CLAMPED.get();
        assert!(visited <= nodes, "{offsets} offsets looked at {visited} paths among {nodes} nodes");
        assert_eq!(
            pointer.offsets,
            HashMap::from([("screen/#0/first".to_owned(), 30.0)]),
            "an offset stays while the layout leaves its node scrolled, and the others go"
        );
        CLAMPED.with(|visited| visited.set(0));
        pointer.clamp(&frame, &Value::Null);
        assert_eq!(CLAMPED.get(), nodes, "one offset is as cheap as many");
    }
}
