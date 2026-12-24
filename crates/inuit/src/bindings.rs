//! A live screen owns one immutable template. Keep the names omitted from
//! layout inputs as offsets, never references into the previous frame.
use super::{Full, Kind, Saved, Scratch, Screen};
use inuit_core::{Node, json::Json, tree::Row};
use std::{collections::BTreeMap, ops::Range};

pub(super) struct Bindings {
    context: Vec<u8>,
    text: Vec<[usize; 2]>,
    key_bindings: Vec<usize>,
    strings: String,
    classes: Vec<Range<usize>>,
    names: Vec<[Range<usize>; 5]>,
    rows: Vec<(usize, Range<usize>, Range<usize>)>,
    templates: Vec<u32>,
    items: Vec<(Range<usize>, usize)>,
}

impl Bindings {
    pub(super) fn capture(screen: &Screen<'_>, scopes: &[Row<'_>], context: &[u8], budget: usize) -> Option<Self> {
        inuit_inaug::binding()?;
        if !screen.warnings.is_empty() || context.len() > 256 * 1024 { return None; }
        // A direct rebind needs at least one nonempty string borrowed from the data.
        let is_bound = |text: &str| !text.is_empty() && context.as_ptr_range().contains(&text.as_ptr());
        if !screen.nodes.iter().any(|node| is_bound(node.text)) { return None; }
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
        let mut text = Vec::with_capacity(screen.nodes.len());
        let mut key_bindings = Vec::new();
        let (mut rows, mut templates, mut items) = (Vec::new(), Vec::new(), Vec::new());
        for (index, n) in screen.nodes.iter().enumerate() {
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
            let offset = (n.text.as_ptr() as usize).wrapping_sub(context.as_ptr() as usize);
            let bound = is_bound(n.text);
            // frame_context serializes compact JSON. Rebind can only replace
            // one of these exact string values, never its property name.
            if bound && (context[..offset].ends_with(b"\"id\":\"") || context[..offset].ends_with(b"\"key\":\"")) {
                key_bindings.push(index);
            }
            text.push(if bound { [offset, n.text.len()] } else { [0, 0] });
            names.push([store(n.key)?, store(n.path)?, store(n.event)?, store(if bound { "" } else { n.text })?, span]);
        }
        // A string edit cannot change an unbound key. Only screens that
        // display a key as text need scope addresses on a direct rebind.
        if !key_bindings.is_empty() {
            for row in scopes {
                let start = (templates.len(), items.len());
                templates.extend_from_slice(row.template);
                for &(list, position) in row.items { items.push((store(list)?, position)); }
                rows.push((row.index, start.0..templates.len(), start.1..items.len()));
            }
        }
        if classes.len() * size_of::<Json>() + rows.len() * size_of::<Row>()
            + templates.len() * size_of::<u32>() + items.len() * size_of::<(&str, usize)>() > room { return None; }
        Some(Self { context: context.to_vec(), text, key_bindings, strings, classes, names, rows, templates, items })
    }

    pub(super) fn rebind<'a>(&mut self, saved: &[Saved], context: &'a [u8], scale: f32, scratch: &mut Scratch<'a>)
        -> Result<Option<(Screen<'a>, Option<&'a [Row<'a>]>)>, Full>
    {
        // The native matcher looks for one changed string. An identical
        // redraw already has the right offsets, including after an edit.
        if self.context != context {
            if context.len() > 256 * 1024 || !inuit_inaug::binding().is_some_and(|b| b.rebind(&self.context, context, &mut self.text)) {
                return Ok(None);
            }
            self.context.clear();
            self.context.extend_from_slice(context);
        }
        let strings = scratch.put_str(&self.strings)?;
        let classes = scratch.init_with(self.classes.len(), |i| Json::Str(&strings[self.classes[i].clone()]))?;
        let nodes = scratch.init_with(saved.len(), |i| {
            let [key, path, event, literal, span] = &self.names[i];
            let [at, len] = self.text[i];
            let text = if len == 0 { &strings[literal.clone()] } else {
                std::str::from_utf8(&context[at..at + len]).expect("a complete JSON string")
            };
            Node { text, name: text, key: &strings[key.clone()],
                path: &strings[path.clone()], event: &strings[event.clone()], classes: &classes[span.clone()], ..saved[i].input }
        })?;
        let screen = Screen { nodes, scale, warnings: &[], images: &[], paths: &[] };
        if self.key_bindings.iter().all(|&i| nodes[i].text == saved[i].text) {
            return Ok(Some((screen, None)));
        }
        let templates = scratch.put_slice(&self.templates)?;
        let items = scratch.init_with(self.items.len(), |i| (&strings[self.items[i].0.clone()], self.items[i].1))?;
        let rows = scratch.init_with(self.rows.len(), |i| {
            let (index, template, scope) = &self.rows[i];
            Row { index: *index, template: &templates[template.clone()], items: &items[scope.clone()] }
        })?;
        Ok(Some((screen, Some(rows))))
    }
}
