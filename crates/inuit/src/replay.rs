//! One immutable, owned snapshot for repeated headless draws. Nothing here
//! borrows the caller's JSON, working arena, or a mutable atlas page.
use super::*;
use inuit_core::{Node, json::Json};
use std::ops::Range;

pub(super) struct Replay {
    ir: Vec<u8>,
    context: Vec<u8>,
    viewport: (f32, f32, f32),
    nodes: Vec<Node<'static>>,
    strings: String,
    names: Vec<[usize; 7]>,
    classes: Vec<Range<usize>>,
    inline: Vec<inuit_core::tree::Inline<'static>>,
    ends: Vec<(usize, usize)>,
    layout: Vec<LayoutNode<'static>>,
    glyphs: Vec<inuit_text::Placed>,
    cells: Vec<inuit_text::Cell>,
    runs: Vec<(Range<usize>, Range<usize>)>,
    order: Vec<u32>,
    records: Vec<DrawRecord>,
}

// Consecutive labels often have the same local positions even when their
// colours or screen origins differ. Compare only the end of the saved run.
fn save_run<T: Copy + PartialEq>(saved: &mut Vec<T>, run: &[T]) -> Range<usize> {
    if saved.ends_with(run) { return saved.len() - run.len()..saved.len(); }
    let start = saved.len();
    saved.extend_from_slice(run);
    start..saved.len()
}

impl Replay {
    pub(super) fn matches(&self, ir: &[u8], context: &[u8], viewport: (f32, f32, f32)) -> bool {
        self.viewport == viewport && self.ir == ir && self.context == context
    }

    pub(super) fn capture(ir: &[u8], context: &[u8], viewport: (f32, f32, f32), frame: &Frame<'_>) -> Option<Self> {
        let screen = &frame.screen;
        if ir.len().saturating_add(context.len()) > 256 * 1024 || !frame.images.is_empty()
            || !frame.secure_fields.is_empty() || !screen.warnings.is_empty() || !frame.layout.warnings.is_empty()
            || screen.nodes.iter().any(|n| matches!(n.kind, Kind::Input | Kind::Image) || n.semantics.is_some()
                || n.inline.iter().any(|span| span.link.is_some()))
            || frame.layout.nodes.iter().any(|n| !n.plain_cells.is_empty()) {
            return None;
        }
        let mut strings = String::new();
        let mut store = |s: &str| {
            let start = strings.len();
            strings.push_str(s);
            start..strings.len()
        };
        let count = screen.nodes.len();
        let mut nodes = Vec::with_capacity(count);
        let mut names = Vec::with_capacity(count);
        let mut classes = Vec::new();
        let mut inline = Vec::new();
        let mut ends = Vec::with_capacity(count);
        for n in screen.nodes {
            nodes.push(Node { focused: n.focused, pressed: n.pressed, ..inputs(*n) });
            // The six strings are contiguous. Classes follow the last boundary.
            let text = store(n.text);
            names.push([text.start, text.end, store(n.name).end, store(n.bind).end,
                store(n.event).end, store(n.key).end, store(n.path).end]);
            for c in n.classes { classes.push(store(c.str()?)); }
            inline.extend(paint_runs(*n));
            ends.push((classes.len(), inline.len()));
        }
        let mut glyphs = Vec::new();
        let mut cells = Vec::new();
        let mut runs = Vec::new();
        let layout = frame.layout.nodes.iter().map(|n| {
            let text = n.text.map(|t| {
                runs.push((save_run(&mut glyphs, t.glyphs), save_run(&mut cells, t.cells)));
                TextLayout { glyphs: &[], cells: &[], ..t }
            });
            LayoutNode { text, plain_cells: &[], ..*n }
        }).collect();
        Some(Self { ir: ir.to_vec(), context: context.to_vec(), viewport, nodes, strings, names, classes,
            inline, ends, layout, glyphs, cells, runs, order: frame.layout.paint_indices.to_vec(), records: frame.records.to_vec() })
    }

    pub(super) fn frame<'a>(&'a self, arena: &'a mut [u8], atlas: &'a Atlas<'_>) -> Result<Frame<'a>, FrameError> {
        let scratch = &mut Scratch::new(arena);
        let classes = scratch.init_with(self.classes.len(), |i| Json::Str(&self.strings[self.classes[i].clone()]))?;
        let mut start = (0, 0);
        let nodes = scratch.put_slice_mut(&self.nodes)?;
        for (i, node) in nodes.iter_mut().enumerate() {
            let [text, name, bind, event, key, path, stop] = self.names[i];
            node.text = &self.strings[text..name];
            node.name = &self.strings[name..bind];
            node.bind = &self.strings[bind..event];
            node.event = &self.strings[event..key];
            node.key = &self.strings[key..path];
            node.path = &self.strings[path..stop];
            let end = self.ends[i];
            node.classes = &classes[start.0..end.0];
            node.inline = &self.inline[start.1..end.1];
            start = end;
        }
        let mut runs = self.runs.iter();
        let laid = scratch.init_with(self.layout.len(), |i| {
            let n = self.layout[i];
            let text = n.text.map(|t| {
                let (g, c) = runs.next().expect("one run per text");
                TextLayout { glyphs: &self.glyphs[g.clone()], cells: &self.cells[c.clone()], ..t }
            });
            LayoutNode { text, ..n }
        })?;
        let (width, height, scale) = self.viewport;
        Ok(Frame {
            rebound: &[],
            scroll_rebound: false,
            rows: Some(&[]),
            screen: Screen { nodes, scale, warnings: &[], images: &[], paths: &[] },
            layout: Layout { nodes: laid, width: width * scale, height: height * scale, warnings: &[], paint_indices: &self.order },
            records: &self.records,
            pages: atlas.pages().iter().map(|p| MaskPage { width: p.width, height: p.height, pixels: &p.data }).collect(),
            marks: atlas.pages().iter().map(|p| p.mark).collect(),
            images: Vec::new(), input_stops: Vec::new(), secure_fields: Vec::new(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const IR: &[u8] = br#"{"version":7,"root":[
        {"kind":"text","bind":"title","style":{"classes":["font-bold"],"fontWeight":700}},
        {"kind":"text","content":"Next"}]}"#;
    const DATA: &[u8] = br#"{"title":"First","other":"Third"}"#;

    fn host() -> Host {
        Host::from_font(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0).unwrap()
    }

    #[test]
    fn equal_bytes_in_new_allocations_replay_the_whole_frame() {
        let mut cold = host();
        let expected = cold.frame(IR, DATA, 200., 80., 2.).unwrap();
        let mut warm = host();
        let (ir, data) = (IR.to_vec(), DATA.to_vec());
        warm.frame(&ir, &data, 200., 80., 2.).unwrap();
        let saved = warm.replay.as_ref().unwrap();
        // Six adjacent strings need at most seven offsets per node.
        assert!(std::mem::size_of_val(saved.names.as_slice()) <= 7 * size_of::<usize>() * saved.nodes.len());
        let records = saved.records.as_ptr();
        let (copy, context) = (ir.clone(), data.clone());
        drop((ir, data));
        let frame = warm.frame(&copy, &context, 200., 80., 2.).unwrap();
        assert_eq!(frame.records.as_ptr(), records);
        assert_eq!(frame.screen, expected.screen);
        assert_eq!(frame.layout, expected.layout);
        assert_eq!(frame.records, expected.records);
        assert_eq!(frame.marks, expected.marks);
    }

    #[test]
    fn styled_labels_replay_owned_runs_but_links_keep_their_actions() {
        let ir = br##"{"version":7,"root":[
            {"kind":"text","style":{"classes":["font-bold"]},"parts":[
                {"kind":"expr","value":"a","style":{"foregroundColor":"transparent"}},
                {"kind":"expr","value":"b","style":{"foregroundColor":"#aa4411"}}]},
            {"kind":"text","style":{"classes":["font-bold"]},"parts":[
                {"kind":"expr","value":"a","style":{"foregroundColor":"#225588"}},
                {"kind":"expr","value":"b","style":{"foregroundColor":"#ee5500"}}]},
            {"kind":"text","content":"Next"},
            {"kind":"text","parts":[{"kind":"literal","value":"End","style":{"fontSize":20}}]}]}"##;
        let data = br#"{"a":"A","b":"BC"}"#;
        let mut cold = host();
        let expected = cold.frame(ir, data, 200., 100., 1.).unwrap();
        let mut warm = host();
        warm.frame(&ir.to_vec(), &data.to_vec(), 200., 100., 1.).unwrap();
        let records = warm.replay.as_ref().unwrap().records.as_ptr();
        let frame = warm.frame(ir, data, 200., 100., 1.).unwrap();
        assert_eq!(frame.records.as_ptr(), records);
        assert_eq!(frame.screen, expected.screen);
        assert_eq!(frame.layout, expected.layout);
        let a = frame.layout.nodes[1].text.unwrap();
        let b = frame.layout.nodes[2].text.unwrap();
        assert!(!a.cells.is_empty());
        assert!(std::ptr::eq(a.glyphs, b.glyphs));
        assert!(std::ptr::eq(a.cells, b.cells));
        assert_eq!(software(&frame), software(&expected));
        let moved = warm.frame(ir, br#"{"a":"AB","b":"C"}"#, 200., 100., 1.).unwrap();
        assert_eq!(moved.screen.nodes[1].inline[0].end, 2);
        assert_ne!(software(&moved), software(&expected));

        let link = br#"{"version":7,"root":[{"kind":"text","parts":[{"kind":"literal","value":"Go","link":"go","onClick":"/go"}]}]}"#;
        for _ in 0..2 {
            let frame = warm.frame(link, data, 200., 100., 1.).unwrap();
            assert!(frame.screen.nodes[1].inline[0].link.is_some());
            assert!(warm.replay.is_none());
        }
    }

    #[test]
    fn edits_in_place_and_each_viewport_change_miss_the_snapshot() {
        let mut host = host();
        let (mut ir, mut data) = (IR.to_vec(), DATA.to_vec());
        host.frame(&ir, &data, 200., 80., 1.).unwrap();
        data.copy_from_slice(br#"{"title":"Later","other":"Third"}"#);
        let frame = host.frame(&ir, &data, 200., 80., 1.).unwrap();
        assert_eq!(frame.screen.nodes[1].text, "Later");
        let title = ir.windows(5).position(|s| s == b"title").unwrap();
        ir[title..title + 5].copy_from_slice(b"other");
        let frame = host.frame(&ir, &data, 200., 80., 1.).unwrap();
        assert_eq!(frame.screen.nodes[1].text, "Third");
        for (w, h, scale) in [(150., 80., 1.), (150., 90., 1.), (150., 90., 2.)] {
            let frame = host.frame(&ir, &data, w, h, scale).unwrap();
            assert_eq!((frame.layout.width, frame.layout.height), (w * scale, h * scale));
            assert_eq!(frame.screen.scale, scale);
        }
    }

    #[test]
    fn input_values_are_never_kept_in_a_snapshot() {
        let mut host = host();
        host.frame(IR, DATA, 200., 80., 1.).unwrap();
        for secure in [true, false] {
            let ir = json!({"version":7,"root":[{"kind":"input","bind":"title","secure":secure}]}).to_string();
            let frame = host.frame(ir.as_bytes(), DATA, 200., 80., 1.).unwrap();
            assert_eq!(frame.screen.nodes[1].kind, Kind::Input);
            assert_eq!(!frame.secure_fields.is_empty(), secure);
            assert!(host.replay.is_none());
        }
    }

    #[test]
    fn installing_bold_replaces_the_snapshot_and_its_glyphs() {
        let mut host = host();
        let regular = host.frame(IR, DATA, 200., 80., 1.).unwrap().records.to_vec();
        assert!(host.replay.is_some());
        host.borrow_bold_font(include_bytes!("../../../examples/fonts/Geist-Bold.ttf"), 0).unwrap();
        assert!(host.replay.is_none());
        let bold = host.frame(IR, DATA, 200., 80., 1.).unwrap().records.to_vec();
        assert_ne!(bold, regular);
        assert_eq!(host.frame(IR, DATA, 200., 80., 1.).unwrap().records, bold);
    }
}
