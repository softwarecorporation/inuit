//! Offsets live in points, so moving the panel between displays keeps its place.
use crate::{Frame, tap_line};
use inuit_core::tree::{Axis, Kind};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Pointer {
    position: Option<(f32, f32)>,
    /// The pointer is a finger that scrolled. A finger is no pointer: it marks
    /// no row as hovered until a pointer says where it is.
    finger: bool,
    offsets: HashMap<String, f32>,
    hover: Option<(String, String)>,
    down: Option<(String, String)>,
    pressed: Option<(String, String)>,
    styles: HashMap<String, Value>,
}

fn ancestors(frame: &Frame<'_>, start: u32) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(start as usize), |&i| {
        let parent = frame.screen.nodes[i].parent as usize;
        (parent != i).then_some(parent)
    })
}

fn utilities(node: &inuit_core::Node<'_>, prefix: &str) -> Option<(String, String)> {
    let classes = node.classes.iter().filter_map(|c| c.str()?.strip_prefix(prefix))
        .collect::<Vec<_>>().join(" ");
    (!classes.is_empty()).then(|| (node.path.to_owned(), classes))
}

fn target<'a>(frame: &'a Frame<'_>, point: Option<(f32, f32)>) -> Option<&'a inuit_core::Node<'a>> {
    let (x, y) = point?;
    let hit = frame.layout.hit(x, y)?;
    if let Some(index) = frame.screen.pressable(hit) {
        return frame.screen.node(index);
    }
    // Inputs and buttons without an event still report a held pointer.
    ancestors(frame, hit).map(|i| &frame.screen.nodes[i])
        .take_while(|node| !node.disabled)
        .find(|node| matches!(node.kind, Kind::Button | Kind::Input))
}

pub(super) fn disabled(frame: &Frame<'_>, x: f32, y: f32) -> bool {
    frame.layout.hit(x, y).is_some_and(|hit| ancestors(frame, hit).any(|i| frame.screen.nodes[i].disabled))
}

pub(super) fn resolve(classes: &str) -> Result<Value, String> {
    let ir = inuit_crepus::lower(&format!("div {classes}\n  spacer\n"), &json!({}))
        .map_err(|e| e.to_string())?;
    let mut ir: Value = serde_json::from_str(&ir).map_err(|e| e.to_string())?;
    Ok(ir["root"][0]["style"].take())
}

impl Pointer {
    pub fn bind(&self, context: &mut Value) {
        if !context["inuit"].is_object() {
            context["inuit"] = json!({});
        }
        if !self.offsets.is_empty() {
            context["inuit"]["scroll"] = json!(self.offsets);
        }
        if let Some((path, _)) = &self.down {
            context["inuit"]["pressPath"] = json!(path);
        }
        for (name, state) in [("hover", &self.hover), ("pressed", &self.pressed)] {
            if let Some((path, classes)) = state {
                context["inuit"][name] = json!({(path): self.styles[classes]});
            }
        }
    }

    pub fn down(&mut self, frame: &Frame<'_>, x: f32, y: f32, scale: f32) {
        self.finger = false;
        self.position = Some((x / scale, y / scale));
        self.down = target(frame, Some((x, y))).map(|n| (n.path.to_owned(), n.event.to_owned()));
    }

    pub fn up(&mut self, frame: &Frame<'_>, x: f32, y: f32, scale: f32) -> Option<Value> {
        // A finger that scrolled lifts over no row. A mouse that releases
        // hovers where it is.
        self.track(frame, (!self.finger).then_some((x, y)), scale);
        if self.down.take()?.1.is_empty() {
            return None;
        }
        Some(tap_line(frame, x, y, Value::Null))
    }

    pub fn track(&mut self, frame: &Frame<'_>, point: Option<(f32, f32)>, scale: f32) {
        if point.is_some() {
            self.finger = false;
        }
        self.position = point.map(|(x, y)| (x / scale, y / scale));
        if let Some((path, event)) = &self.down {
            if target(frame, point).is_none_or(|n| n.path != path || n.event != event) {
                self.down = None;
            }
        }
    }

    /// Re-hit the stationary pointer after scrolling or replacing rows.
    pub fn hover(&mut self, frame: &Frame<'_>, scale: f32) -> Result<bool, String> {
        let point = self.position.map(|(x, y)| (x * scale, y * scale));
        self.track(frame, point, scale);
        let next = point.and_then(|(x, y)| {
            let hit = frame.layout.hit(x, y)?;
            ancestors(frame, hit).take_while(|&i| !frame.screen.nodes[i].disabled)
                .find_map(|i| utilities(&frame.screen.nodes[i], "hover:"))
        });
        let pressed = self.down.as_ref()
            .and_then(|_| utilities(target(frame, point)?, "active:"));
        if self.hover == next && self.pressed == pressed {
            let drawn = frame.screen.nodes.iter().find(|n| n.pressed).map(|n| n.path);
            return Ok(drawn != self.down.as_ref().map(|(path, _)| path.as_str()));
        }
        for (_, classes) in next.iter().chain(&pressed) {
            // Native preserves pseudo-classes but skips their effects. Resolve
            // the underlying utilities with its normal style rules once.
            if !self.styles.contains_key(classes) {
                self.styles.insert(classes.clone(), resolve(classes)?);
            }
        }
        self.hover = next;
        self.pressed = pressed;
        Ok(true)
    }

    pub fn clamp(&mut self, frame: &Frame<'_>, scale: f32) {
        self.offsets.retain(|path, offset| {
            let Some(i) = frame.screen.nodes.iter().position(|node| node.path == path) else {
                return false;
            };
            *offset = frame.layout.nodes[i].scroll / scale;
            *offset > 0.0
        });
    }

    pub fn wheel(
        &mut self,
        frame: &Frame<'_>,
        scale: f32,
        x: f32,
        y: f32,
        dx: f32,
        dy: f32,
    ) -> bool {
        self.track(frame, Some((x, y)), scale);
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
        self.track(frame, None, scale);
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
        let Some(hit) = frame.layout.hit(x, y) else {
            return false;
        };
        for i in ancestors(frame, hit) {
            let node = &frame.screen.nodes[i];
            let laid = &frame.layout.nodes[i];
            if laid.scroll_max == 0.0 {
                continue;
            }
            let delta = if node.axis == Axis::Row { dx } else { dy };
            let old = self.offsets.get(node.path).copied().unwrap_or(0.0);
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
        self.reveal_index(frame, scale, index, 0.0)
    }

    pub fn reveal_index(&mut self, frame: &Frame<'_>, scale: f32, index: u32, margin: f32) -> bool {
        let mut target = frame.layout.nodes[index as usize].rect;
        let margin = margin * scale;
        target.x -= margin;
        target.y -= margin;
        target.w += 2.0 * margin;
        target.h += 2.0 * margin;
        let mut changed = false;
        for i in ancestors(frame, index).skip(1) {
            let node = &frame.screen.nodes[i];
            if !matches!(node.kind, Kind::Scroll | Kind::List) {
                continue;
            }
            let laid = &frame.layout.nodes[i];
            let rect = laid.rect;
            let row = node.axis == Axis::Row;
            let (start, length, room) = if row {
                (target.x - rect.x, target.w, rect.w)
            } else {
                (target.y - rect.y, target.h, rect.h)
            };
            let delta = if start < 0.0 || length > room {
                start
            } else {
                (start + length - room).max(0.0)
            };
            let offset = (laid.scroll + delta).clamp(0.0, laid.scroll_max);
            if offset != laid.scroll {
                self.offsets.insert(node.path.to_owned(), offset / scale);
                changed = true;
                if row {
                    target.x -= offset - laid.scroll;
                } else {
                    target.y -= offset - laid.scroll;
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
        let index = frame.screen.find(key).ok_or_else(|| format!("no node has the key `{key}`"))?;
        let rect = frame.layout.nodes[index as usize].rect;
        let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let scale = frame.screen.scale;
        if down.is_some() {
            self.0.down(frame, x, y, scale);
        } else if let Some(line) = self.0.up(frame, x, y, scale) {
            emit(line);
        }
        self.0.hover(frame, scale)?;
        if let Some(state) = context["inuit"].as_object_mut() {
            state.remove("hover");
            state.remove("pressed");
            state.remove("pressPath");
        }
        self.0.bind(context);
        Ok(true)
    }
}
