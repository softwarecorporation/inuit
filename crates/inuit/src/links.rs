//! An anchor has one identity in reading order, but can occupy many visual cells.
use crate::{Frame, Rect, boxed};
use inuit_core::tree::{Inline, Link};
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

    /// Keep local cells for focus reveal, including those outside the scroll view.
    pub(super) fn reading_parts(&self, index: usize) -> Option<Vec<Part<'a>>> {
        self.parts(index, Some)
    }

    /// Clip before taking the union: a hidden line can be wider than the visible one.
    pub(super) fn visible_parts(&self, index: usize) -> Option<Vec<Part<'a>>> {
        self.parts(index, |cell| {
            let local = if self.screen.nodes[index].style.clip {
                cell.intersect(self.layout.nodes[index].rect)?
            } else { cell };
            Some(crate::reader_rect(self, index, local))
        })
    }

    /// Row identity needs the same spoken groups as the reader, without paths or bounds.
    pub(super) fn reading_groups(&self, index: usize) -> Option<impl Iterator<Item = (usize, &'a [Inline<'a>], &'a str)>> {
        let node = &self.screen.nodes[index];
        if !node.inline.iter().any(|r| r.link.is_some()) { return None; }
        Some(node.inline.chunk_by(|a, b| a.link == b.link).scan(0, move |offset, group| {
            let end = group.last()?.end;
            let start = std::mem::replace(offset, end);
            let text = group[0].link.and_then(|l| l.label).unwrap_or(&node.text[start..end]);
            Some((start, group, text))
        }))
    }

    fn parts(&self, index: usize, project: impl Fn(Rect) -> Option<Rect>) -> Option<Vec<Part<'a>>> {
        let groups = self.reading_groups(index)?;
        let node = &self.screen.nodes[index];
        let mut parts = Vec::new();
        let mut spans = Vec::with_capacity(node.inline.len());
        for (start, group, text) in groups {
            let link = group[0].link;
            spans.resize(spans.len() + group.len(), parts.len());
            parts.push(Part {
                path: link.map_or_else(|| format!("{}/#text:{start}", node.path), |l| l.path.to_owned()),
                text, link, focused: group[0].focused, rect: Rect::ZERO,
            });
        }
        let laid = &self.layout.nodes[index];
        let (x, y) = laid.text_origin;
        for c in laid.cells() {
            // The clamp marker belongs to the paragraph, not a source span.
            let Some(&part) = spans.get(c.span) else { continue };
            let rect = &mut parts[part].rect;
            let cell = Rect::new(x + c.left, y + c.top, c.right - c.left, c.bottom - c.top);
            let Some(cell) = project(cell) else { continue };
            if cell.is_empty() { continue; }
            if rect.is_empty() { *rect = cell; continue; }
            let left = rect.x.min(cell.x);
            let top = rect.y.min(cell.y);
            *rect = Rect::new(left, top, rect.right().max(cell.right()) - left, rect.bottom().max(cell.bottom()) - top);
        }
        Some(parts)
    }
}
