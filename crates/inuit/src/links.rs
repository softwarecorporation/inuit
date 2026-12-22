//! An anchor has one identity in reading order, but can occupy many visual cells.
use crate::{Frame, Rect, boxed};
use inuit_core::tree::Link;
use serde_json::{Value, json};

pub(super) fn event(link: &Link<'_>) -> Value {
    json!({"type":"event", "event":link.event, "key":link.key, "path":link.path})
}

pub(super) struct Part<'a> {
    pub path: String,
    pub text: &'a str,
    pub link: Option<&'a Link<'a>>,
    pub focused: bool,
    pub rect: Rect,
}

impl<'a> Frame<'a> {
    pub(super) fn link_at(&self, hit: u32, x: f32, y: f32) -> Option<&'a Link<'a>> {
        let index = hit as usize;
        let node = &self.screen.nodes[index];
        if node.inline.is_empty() || node.disabled || boxed(&self.screen, node.parent) { return None; }
        let [x, y] = inuit_scene::mapping(&self.screen, &self.layout, index)?.point(x, y);
        let laid = &self.layout.nodes[index];
        let (ox, oy) = laid.text_origin;
        let cell = laid.cells().iter().find(|c| ox + c.left <= x && x < ox + c.right && oy + c.top <= y && y < oy + c.bottom)?;
        node.inline.get(cell.span)?.link
    }

    pub(super) fn link_by_path(&self, path: &str, name: Option<&str>) -> Option<&'a Link<'a>> {
        let (parent, _) = path.rsplit_once('/')?;
        let node = self.screen.nodes.iter().find(|n| n.path == parent)?;
        if node.disabled || boxed(&self.screen, node.parent) { return None; }
        let mut start = 0;
        for group in node.inline.chunk_by(|a, b| a.link == b.link) {
            let end = group.last()?.end;
            if let Some(link) = group[0].link && link.path == path && name.is_none_or(|s| s == link.label.unwrap_or(&node.text[start..end])) {
                return Some(link);
            }
            start = end;
        }
        None
    }

    /// Split the spoken sentence once, in logical order. Use the union for a
    /// reader's bounding box only, never to decide which action a tap selects.
    pub(super) fn reading_parts(&self, index: usize) -> Option<Vec<Part<'a>>> {
        let node = &self.screen.nodes[index];
        if !node.inline.iter().any(|r| r.link.is_some()) { return None; }
        let mut parts = Vec::new();
        let mut spans = Vec::with_capacity(node.inline.len());
        let mut start = 0;
        for group in node.inline.chunk_by(|a, b| a.link == b.link) {
            let end = group.last()?.end;
            let link = group[0].link;
            spans.resize(spans.len() + group.len(), parts.len());
            parts.push(Part {
                path: link.map_or_else(|| format!("{}/#text:{start}", node.path), |l| l.path.to_owned()),
                text: link.and_then(|l| l.label).unwrap_or(&node.text[start..end]),
                link, focused: group[0].focused, rect: Rect::ZERO,
            });
            start = end;
        }
        let laid = &self.layout.nodes[index];
        let (x, y) = laid.text_origin;
        for c in laid.cells() {
            // The clamp marker belongs to the paragraph, not a source span.
            let Some(&part) = spans.get(c.span) else { continue };
            let rect = &mut parts[part].rect;
            let cell = Rect::new(x + c.left, y + c.top, c.right - c.left, c.bottom - c.top);
            if cell.is_empty() { continue; }
            if rect.is_empty() { *rect = cell; continue; }
            let left = rect.x.min(cell.x);
            let top = rect.y.min(cell.y);
            *rect = Rect::new(left, top, rect.right().max(cell.right()) - left, rect.bottom().max(cell.bottom()) - top);
        }
        Some(parts)
    }
}
