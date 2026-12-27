//! An anchor has one identity in reading order, but can occupy many visual cells.
use crate::{Frame, Rect, boxed};
use inuit_core::tree::{Inline, Link};
use serde_json::{Value, json};

// Count spoken anchors, not the styled runs within each anchor.
pub(super) fn repeated<'a>(
    groups: impl Iterator<Item = (usize, &'a [Inline<'a>], &'a str)>,
    seen: &mut std::collections::HashMap<(&'a str, &'a str, &'a str), bool>,
) {
    for (_, group, text) in groups {
        if let Some(link) = group[0].link {
            seen.entry((link.path, text, link.event)).and_modify(|v| *v = true).or_insert(false);
        }
    }
}

pub(super) fn event(link: &Link<'_>) -> Value {
    json!({"type":"event", "event":link.event, "key":link.key, "path":link.path})
}

// The live screen groups siblings together, but lowering visits a subtree
// before its next sibling. Keep both coordinates local to this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Anchor {
    pub node: usize,
    pub order: usize,
    pub end: Option<usize>,
}

pub(super) struct Part<'a> {
    pub end: usize,
    pub path: String,
    pub text: &'a str,
    pub link: Option<&'a Link<'a>>,
    pub focused: bool,
    pub rect: Rect,
}

/// Visual cells may arrive out of reading order. Reuse one map and one
/// set of bounds across a walk, without keeping the largest row alive.
#[derive(Default)]
pub(super) struct Bounds {
    spans: Vec<usize>,
    rects: Vec<Rect>,
}

impl<'a> Frame<'a> {
    pub(super) fn link_at(&self, hit: u32, x: f32, y: f32) -> Option<&'a Link<'a>> {
        inuit_scene::link_at(&self.screen, &self.layout, hit, x, y)
    }

    pub(super) fn anchor(&self, node: usize, end: Option<usize>) -> Anchor {
        let mut order = 0;
        let mut found = false;
        super::visit(&self.screen, 0, &mut |index, _| {
            found |= index == node;
            if !found { order += 1; }
        });
        Anchor { node, order, end }
    }

    pub(super) fn link_by_path(&self, path: &str) -> Option<&'a Link<'a>> {
        let mut found = None;
        for (index, node) in self.screen.nodes.iter().enumerate() {
            let Some(groups) = self.reading_groups(index) else { continue };
            for (_, group, _) in groups {
                let Some(link) = group[0].link else { continue };
                if link.path != path { continue; }
                if found.is_some() { return None; }
                if node.disabled || boxed(&self.screen, node.parent) { return None; }
                found = Some(link);
            }
        }
        found
    }

    /// Keep local cells for focus reveal, including those outside the scroll view.
    pub(super) fn reading_parts(&self, index: usize, bounds: &mut Bounds) -> Option<impl Iterator<Item = Part<'a>>> {
        self.parts(index, bounds, Some)
    }

    /// Clip before taking the union: a hidden line can be wider than the visible one.
    pub(super) fn visible_parts(&self, index: usize, bounds: &mut Bounds, target: crate::ReaderTarget) -> Option<impl Iterator<Item = Part<'a>>> {
        self.parts(index, bounds, move |cell| {
            let local = if self.screen.nodes[index].style.clip {
                cell.intersect(self.layout.nodes[index].rect)?
            } else { cell };
            Some(crate::reader_rect(self, index, local, target))
        })
    }

    /// Row identity needs the same spoken groups as the reader, without paths or bounds.
    pub(super) fn reading_groups(&self, index: usize) -> Option<impl Iterator<Item = (usize, &'a [Inline<'a>], &'a str)> + Clone> {
        let node = &self.screen.nodes[index];
        if !node.inline.iter().any(|r| r.link.is_some()) { return None; }
        Some(node.inline.chunk_by(|a, b| a.link == b.link).scan(0, move |offset, group| {
            let end = group.last()?.end;
            let start = std::mem::replace(offset, end);
            let text = group[0].link.and_then(|l| l.label).unwrap_or(&node.text[start..end]);
            Some((start, group, text))
        }))
    }

    fn parts(&self, index: usize, bounds: &mut Bounds, project: impl Fn(Rect) -> Option<Rect>) -> Option<impl Iterator<Item = Part<'a>>> {
        let groups = self.reading_groups(index)?;
        let node = &self.screen.nodes[index];
        let Bounds { spans, rects } = bounds;
        spans.clear();
        spans.reserve(node.inline.len());
        rects.clear();
        for (_, group, _) in groups.clone() {
            spans.resize(spans.len() + group.len(), rects.len());
            rects.push(Rect::ZERO);
        }
        let laid = &self.layout.nodes[index];
        let (x, y) = laid.text_origin;
        for c in laid.cells() {
            // The clamp marker belongs to the paragraph, not a source span.
            let Some(&part) = spans.get(c.span) else { continue };
            let rect = &mut rects[part];
            let cell = Rect::new(x + c.left, y + c.top, c.right - c.left, c.bottom - c.top);
            let Some(cell) = project(cell) else { continue };
            if cell.is_empty() { continue; }
            if rect.is_empty() { *rect = cell; continue; }
            let left = rect.x.min(cell.x);
            let top = rect.y.min(cell.y);
            *rect = Rect::new(left, top, rect.right().max(cell.right()) - left, rect.bottom().max(cell.bottom()) - top);
        }
        Some(groups.zip(rects.iter()).map(move |((start, group, text), &rect)| {
            let link = group[0].link;
            Part {
                end: group.last().unwrap().end,
                path: link.map_or_else(|| format!("{}/#text:{start}", node.path), |l| l.path.to_owned()),
                text, link, focused: group[0].focused, rect,
            }
        }))
    }
}
