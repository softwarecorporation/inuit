//! Offsets live in points, so moving the panel between displays keeps its place.
use crate::Frame;
use inuit_core::tree::{Axis, Kind};
use serde_json::{Value, json};
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Pointer {
    position: Option<(f32, f32)>,
    offsets: HashMap<String, f32>,
    hover: Option<(String, String)>,
    styles: HashMap<String, Value>,
}

fn ancestors(frame: &Frame<'_>, start: u32) -> impl Iterator<Item = usize> {
    std::iter::successors(Some(start as usize), |&i| {
        let parent = frame.screen.nodes[i].parent as usize;
        (parent != i).then_some(parent)
    })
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
        if let Some((path, classes)) = &self.hover {
            context["inuit"]["hover"] = json!({(path): self.styles[classes]});
        }
    }

    pub fn track(&mut self, point: Option<(f32, f32)>, scale: f32) {
        self.position = point.map(|(x, y)| (x / scale, y / scale));
    }

    /// Re-hit the stationary pointer after scrolling or replacing rows.
    pub fn hover(&mut self, frame: &Frame<'_>, scale: f32) -> Result<bool, String> {
        let hit = self
            .position
            .and_then(|(x, y)| frame.layout.hit(x * scale, y * scale));
        let next = hit.and_then(|hit| {
            ancestors(frame, hit).find_map(|i| {
                let node = &frame.screen.nodes[i];
                let classes = node
                    .classes
                    .iter()
                    .filter_map(|c| c.str()?.strip_prefix("hover:"))
                    .collect::<Vec<_>>()
                    .join(" ");
                (!classes.is_empty()).then(|| (node.path.to_owned(), classes))
            })
        });
        if self.hover == next {
            return Ok(false);
        }
        if let Some((_, classes)) = &next {
            // Native preserves pseudo-classes but skips their effects. Resolve
            // the underlying utilities with its normal style rules once.
            if !self.styles.contains_key(classes) {
                self.styles.insert(classes.clone(), resolve(classes)?);
            }
        }
        self.hover = next;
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
        self.track(Some((x, y)), scale);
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
        self.reveal_index(frame, scale, index)
    }

    pub fn reveal_index(&mut self, frame: &Frame<'_>, scale: f32, index: u32) -> bool {
        let mut target = frame.layout.nodes[index as usize].rect;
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
