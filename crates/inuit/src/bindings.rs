//! A live screen owns one immutable template. Keep the names omitted from
//! layout inputs as offsets, never references into the previous frame.
use super::{Full, Kind, Saved, SavedInput, Scratch, Screen};
use inuit_core::{Node, json::Json, tree::Row};
use std::{collections::BTreeMap, ops::Range};

// Track only the most recently edited plain string in the caller's JSON.
// Its order and whitespace need not match the serialized frame context.
pub(super) struct StringSlot {
    pub range: Range<usize>,
    pub pointer: String,
    pub frame: Option<Range<usize>>,
}

impl StringSlot {
    pub fn locate(data: &[u8], diff: usize, arena: &mut [u8]) -> Option<Self> {
        fn find(value: Json<'_>, data: &[u8], diff: usize) -> Option<StringSlot> {
            match value {
                Json::Str(s) if data.as_ptr_range().contains(&s.as_ptr()) => {
                    let start = s.as_ptr() as usize - data.as_ptr() as usize;
                    let range = start..start + s.len();
                    (start <= diff && diff <= range.end).then(|| StringSlot { range, pointer: String::new(), frame: None })
                }
                Json::Arr(items) => items.iter().enumerate().find_map(|(i, &item)| {
                    let mut slot = find(item, data, diff)?;
                    slot.pointer.insert_str(0, &format!("/{i}"));
                    Some(slot)
                }),
                Json::Obj(fields) => fields.iter().enumerate().find_map(|(i, field)| {
                    let mut slot = find(field.value, data, diff)?;
                    // serde_json uses the last occurrence of a key.
                    if fields[i + 1..].iter().any(|other| other.key == field.key) { return None; }
                    let key = field.key.replace('~', "~0").replace('/', "~1");
                    slot.pointer.insert_str(0, &format!("/{key}"));
                    Some(slot)
                }),
                _ => None,
            }
        }
        let root = inuit_core::json::parse(data, &mut Scratch::new(arena)).ok()?;
        let slot = find(root, data, diff)?;
        (slot.pointer.len() <= 1024 && !slot.pointer.starts_with("/inuit")).then_some(slot)
    }
}

// Inspect decoded IR, including escaped bindings, conditions and handlers.
// The producer lives outside root. Reject even literal mentions conservatively.
pub(super) fn independent(ir: &[u8], arena: &mut [u8]) -> bool {
    fn mentions_state(value: Json<'_>) -> bool {
        match value {
            Json::Str(s) => s.contains("inuit"),
            Json::Obj(fields) => fields.iter().any(|f| f.key.contains("inuit") || mentions_state(f.value)),
            Json::Arr(items) => items.iter().copied().any(mentions_state),
            _ => false,
        }
    }
    inuit_core::json::parse(ir, &mut Scratch::new(arena)).ok()
        .and_then(|ir| ir.field("root")).is_some_and(|root| !mentions_state(root))
}

pub(super) struct Scroll {
    pub state: Range<usize>,
    pub offsets: BTreeMap<String, f32>,
}

// Borrow only the value covering the first difference in the serialized
// model. With no comparable frame we can still learn a sole escaped value.
#[derive(Default)]
pub(super) struct Escaped<'a> {
    seen: bool,
    diff: Option<usize>,
    source: Option<(&'a str, usize, usize)>,
}

impl<'a> Escaped<'a> {
    pub(super) fn observe(&mut self, previous: Option<&Bindings>, context: &[u8], text: &'a str, at: usize, len: usize) {
        if !self.seen {
            self.diff = previous.filter(|b| !b.scroll)
                .and_then(|b| inuit_inaug::binding().map(|reader| reader.prefix(&b.context, context)));
        }
        if let Some(diff) = self.diff {
            if (at..=at + len).contains(&diff) { self.source = Some((text, at, len)); }
        } else {
            self.source = (!self.seen).then_some((text, at, len));
        }
        self.seen = true;
    }
}

pub(super) struct Bindings {
    pub(super) context: Vec<u8>,
    pub(super) scroll: bool,
    // The native matcher indexes string uses, in screen order, not nodes.
    pub(super) text_nodes: Vec<usize>,
    pub(super) text: Vec<[usize; 2]>,
    // First use and encoded length. [offset, 0] follows earlier plain
    // edits in the native table without exposing escaped bytes as text.
    escaped: Option<(usize, usize)>,
    strings: Box<str>,
    classes: Vec<Range<usize>>,
    names: Vec<[Range<u32>; 5]>,
    rows: Vec<(usize, Range<usize>, Range<usize>)>,
    templates: Vec<u32>,
    items: Vec<(Range<usize>, usize)>,
}

impl Bindings {
    pub(super) fn capture(screen: &Screen<'_>, scopes: &[Row<'_>], context: &[u8], scratch: &mut Scratch<'_>, scroll: Option<&Scroll>, observed: Escaped<'_>) -> Option<Self> {
        let binding = inuit_inaug::binding()?;
        if !screen.warnings.is_empty() || context.len() > 256 * 1024 { return None; }
        // Never infer provenance from equal labels or shortcut row identity.
        let escaped_source = observed.source.filter(|&(_, at, len)| !binding.has_key(context, &[[at, len]]));
        let mut escaped = None;
        let is_bound = |text: &str| !text.is_empty() && context.as_ptr_range().contains(&text.as_ptr());
        if scroll.is_none() && !observed.seen && !screen.nodes.iter().any(|node| is_bound(node.text)) { return None; }
        // A rebind skips group_children, so it can also use the four u32
        // arrays per tree that the full reader just returned to the arena.
        let mut grouping = scratch.temporary();
        grouping.reserve::<[u32; 4]>(screen.nodes.len()).ok()?;
        let budget = grouping.used();
        u32::try_from(budget).ok()?;
        let mut strings = String::new();
        let mut room = budget.checked_sub(std::mem::size_of_val(screen.nodes) + 5 * align_of::<Node>())?;
        let mut store = |s: &str| {
            room = room.checked_sub(s.len())?;
            let start = strings.len();
            strings.push_str(s);
            Some(start..strings.len())
        };
        let mut classes = Vec::new();
        // A single iteration can have many controls but no repeated template.
        let repeat = scopes.iter().any(|row| row.items.iter().any(|&(_, position)| position != 0));
        let mut spans = BTreeMap::<_, Range<usize>>::new();
        let mut names = Vec::with_capacity(screen.nodes.len());
        let mut text = Vec::new();
        let mut text_nodes = Vec::new();
        let (mut rows, mut templates, mut items) = (Vec::new(), Vec::new(), Vec::new());
        for n in screen.nodes {
            if n.semantics.is_some() || !n.inline.is_empty() || n.focused || n.pressed
                || n.name != n.text
                || matches!(n.kind, Kind::Input | Kind::Image) { return None; }
            // Loop iterations share their template's class slice. Its address
            // identifies it only during capture; retain just the offset range.
            let source = std::ptr::from_ref(n.classes);
            let span = if n.classes.is_empty() {
                0..0
            } else if let Some(span) = spans.get(&source) {
                span.clone()
            } else {
                let first = classes.len();
                for c in n.classes {
                    if classes.len() >= budget / size_of::<Json>() { return None; }
                    classes.push(store(c.str()?)?);
                }
                let span = first..classes.len();
                if repeat { spans.insert(source, span.clone()); }
                span
            };
            let decoded = escaped_source.filter(|&(s, _, _)| std::ptr::eq(s, n.text));
            let bound = scroll.is_none() && (decoded.is_some() || is_bound(n.text));
            if bound {
                text_nodes.push(names.len());
                if let Some((_, at, len)) = decoded {
                    escaped.get_or_insert((text.len(), len));
                    text.push([at, 0]);
                } else {
                    let offset = (n.text.as_ptr() as usize).wrapping_sub(context.as_ptr() as usize);
                    text.push([offset, n.text.len()]);
                }
            }
            // Preserve the reader's own suffix, never another row's equal key.
            let path = store(n.path)?;
            let key = if n.key.as_bytes().as_ptr_range().end == n.path.as_bytes().as_ptr_range().end {
                path.end - n.key.len()..path.end
            } else {
                store(n.key)?
            };
            names.push([key, path, store(n.event)?, store(if bound { "" } else { n.text })?, span]
                .map(|r| r.start as u32..r.end as u32));
        }
        // A string edit cannot change an unbound key. Only screens that
        // display a key as text need scope addresses on a direct rebind.
        if scroll.is_some() || binding.has_key(context, &text) {
            for row in scopes {
                let start = (templates.len(), items.len());
                templates.extend_from_slice(row.template);
                for &(list, position) in row.items { items.push((store(list)?, position)); }
                rows.push((row.index, start.0..templates.len(), start.1..items.len()));
            }
        }
        // The JSON reader grows a four-byte buffer by doubling, retaining
        // each allocation. Decoded length never exceeds encoded length.
        let tables = escaped.map_or(0, |(_, len)| 4 * len) + classes.len() * size_of::<Json>() + rows.len() * size_of::<Row>()
            + templates.len() * size_of::<u32>() + items.len() * size_of::<(&str, usize)>();
        // Admission limits the next read. Never take room from this frame's layout.
        room.checked_sub(tables)?;
        let context = if let Some(scroll) = scroll {
            [&context[..scroll.state.start], &context[scroll.state.end..]].concat()
        } else { context.to_vec() };
        Some(Self { context, scroll: scroll.is_some(), text_nodes, text, escaped, strings: strings.into_boxed_str(), classes, names, rows, templates, items })
    }

    pub(super) fn rebind<'a>(&mut self, saved: &[Saved], inputs: &[SavedInput], context: &'a [u8], scale: f32, scratch: &mut Scratch<'a>, scroll: Option<&Scroll>)
        -> Result<Option<(Screen<'a>, Option<&'a [Row<'a>]>, Option<usize>)>, Full>
    {
        if self.scroll != scroll.is_some() { return Ok(None); }
        // Validate the document once, not every label in every row. Scroll
        // bindings use only literals, so they need no source text at all.
        let source = if scroll.is_some() { "" } else {
            if context.len() > 256 * 1024 { return Ok(None); }
            let Ok(source) = std::str::from_utf8(context) else { return Ok(None) };
            source
        };
        let mut replacement = None;
        // Scroll changes can move several subtrees. Restore every row scope
        // and let ordinary layout comparison invalidate each ancestor chain.
        let (first, restore_rows) = if let Some(scroll) = scroll {
            if self.context.strip_prefix(&context[..scroll.state.start]) != Some(&context[scroll.state.end..]) {
                return Ok(None);
            }
            (None, true)
        } else if self.context != context {
            // The native matcher looks for one changed string. An identical
            // redraw already has the right offsets, including after an edit.
            let changed = if let Some(edit) = inuit_inaug::binding().and_then(|b| b.edit(&self.context, context, &mut self.text)) {
                edit
            } else if let Some((index, len)) = self.escaped {
                let at = self.text[index][0];
                if context.len() != self.context.len() || context[..at] != self.context[..at]
                    || context[at + len..] != self.context[at + len..] { return Ok(None); }
                // A structural edit can fit inside the same quotes. Require
                // one complete string before updating the cached document.
                let mark = scratch.mark();
                let Ok(Json::Str(s)) = inuit_core::json::parse(&context[at - 1..=at + len], scratch) else {
                    // SAFETY: no allocation from the failed parse escaped.
                    unsafe { scratch.reset_to(mark) };
                    return Ok(None);
                };
                replacement = Some(s);
                (index, false)
            } else { return Ok(None) };
            self.context.clear();
            self.context.extend_from_slice(context);
            (Some(changed.0), changed.1)
        } else { (Some(self.text.len()), false) };
        let decoded = if let Some(s) = replacement { s }
        else if let Some((index, _)) = self.escaped {
            scratch.put_str(&saved[self.text_nodes[index]].text)?
        } else { "" };
        let strings = scratch.put_str(&self.strings)?;
        let classes = scratch.init_with(self.classes.len(), |i| Json::Str(&strings[self.classes[i].clone()]))?;
        let nodes: &mut [Node<'a>] = scratch.put_slice_mut(inputs)?;
        let mut uses = self.text_nodes.iter().zip(&self.text).peekable();
        for (i, node) in nodes.iter_mut().enumerate() {
            let [key, path, event, literal, span] = self.names[i].clone().map(|r| r.start as usize..r.end as usize);
            let text = match uses.next_if(|&(&index, _)| index == i) {
                None => &strings[literal],
                Some((_, &[_, 0])) => decoded,
                Some((_, &[at, len])) => &source[at..at + len],
            };
            node.text = text;
            node.name = text;
            node.key = &strings[key];
            node.path = &strings[path];
            node.event = &strings[event];
            node.classes = &classes[span];
            if let Some(scroll) = scroll && matches!(node.kind, Kind::Scroll | Kind::List) {
                node.scroll = scroll.offsets.get(node.path).copied().unwrap_or_default() * scale;
            }
        }
        let screen = Screen { nodes, scale, warnings: &[], images: &[], paths: &[] };
        if !restore_rows {
            return Ok(Some((screen, None, first)));
        }
        let templates = scratch.put_slice(&self.templates)?;
        let items = scratch.init_with(self.items.len(), |i| (&strings[self.items[i].0.clone()], self.items[i].1))?;
        let rows = scratch.init_with(self.rows.len(), |i| {
            let (index, template, scope) = &self.rows[i];
            Row { index: *index, template: &templates[template.clone()], items: &items[scope.clone()] }
        })?;
        Ok(Some((screen, Some(rows), first)))
    }
}
