//! A live screen owns one immutable template. Keep the names omitted from
//! layout inputs as offsets, never references into the previous frame.
use super::{Full, Kind, Saved, Scratch, Screen};
use inuit_core::{Node, json::Json};
use std::ops::Range;

pub(super) struct Bindings {
    context: Vec<u8>,
    text: Vec<[usize; 2]>,
    strings: String,
    classes: Vec<Range<usize>>,
    names: Vec<[Range<usize>; 5]>,
}

impl Bindings {
    pub(super) fn capture(screen: &Screen<'_>, context: &[u8], budget: usize) -> Option<Self> {
        inuit_inaug::binding()?;
        if !screen.warnings.is_empty() || context.len() > 256 * 1024 { return None; }
        let mut strings = String::new();
        let mut room = budget.checked_sub(std::mem::size_of_val(screen.nodes) + 2 * align_of::<Node>())?;
        let mut store = |s: &str| {
            room = room.checked_sub(s.len())?;
            let start = strings.len();
            strings.push_str(s);
            Some(start..strings.len())
        };
        let mut classes = Vec::new();
        let mut names = Vec::with_capacity(screen.nodes.len());
        let mut text = Vec::with_capacity(screen.nodes.len());
        for n in screen.nodes {
            if n.semantics.is_some() || !n.inline.is_empty() || n.focused || n.pressed
                || n.name != n.text
                || matches!(n.kind, Kind::Input | Kind::Image) { return None; }
            let first = classes.len();
            for c in n.classes {
                if classes.len() >= budget / size_of::<Json>() { return None; }
                classes.push(store(c.str()?)?);
            }
            let offset = (n.text.as_ptr() as usize).wrapping_sub(context.as_ptr() as usize);
            let bound = !n.text.is_empty() && offset < context.len();
            text.push(if bound { [offset, n.text.len()] } else { [0, 0] });
            names.push([store(n.key)?, store(n.path)?, store(n.event)?, store(if bound { "" } else { n.text })?, first..classes.len()]);
        }
        if classes.len() * size_of::<Json>() > room { return None; }
        text.iter().any(|p| p[1] != 0).then(|| Self { context: context.to_vec(), text, strings, classes, names })
    }

    pub(super) fn rebind<'a>(&mut self, saved: &[Saved], context: &'a [u8], scale: f32, scratch: &mut Scratch<'a>)
        -> Result<Option<Screen<'a>>, Full>
    {
        if context.len() > 256 * 1024 || !inuit_inaug::binding().is_some_and(|b| b.rebind(&self.context, context, &mut self.text)) {
            return Ok(None);
        }
        self.context.clear();
        self.context.extend_from_slice(context);
        let strings = scratch.put_str(&self.strings)?;
        let classes = scratch.init_with(self.classes.len(), |i| Json::Str(&strings[self.classes[i].clone()]))?;
        let nodes = scratch.init_with(saved.len(), |i| {
            let [key, path, event, literal, span] = &self.names[i];
            let [at, len] = self.text[i];
            let text = if len == 0 { &strings[literal.clone()] } else {
                std::str::from_utf8(&context[at..at + len]).expect("a complete JSON string")
            };
            let input = saved[i].input;
            Node { text, name: text, key: &strings[key.clone()],
                path: &strings[path.clone()], event: &strings[event.clone()], classes: &classes[span.clone()], ..input }
        })?;
        Ok(Some(Screen { nodes, scale, warnings: &[], images: &[] }))
    }
}
