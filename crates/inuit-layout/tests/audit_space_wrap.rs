use inuit_core::{read_view_ir, scratch::Scratch};
use inuit_layout::layout;
use inuit_text::{Face, SingleFace, TextMeasurer};

#[test]
fn plain_selection_and_composition_fit_the_same_scratch_as_ink() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"width":280,"height":48}}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let used = |caret, anchor, start, end| {
        let data = format!(r##"{{"s":"{}","inuit":{{"fields":{{"#0":{{"caret":{caret},"anchor":{anchor},"marked":[{start},{end}]}}}}}}}}"##, "abc ".repeat(1024));
        let mut input = vec![0; 256 * 1024];
        let screen = read_view_ir(ir, Some(data.as_bytes()), 1., &mut Scratch::new(&mut input)).unwrap();
        let mut bytes = vec![0; 1024 * 1024];
        let scratch = &mut Scratch::new(&mut bytes);
        let placed = layout(&screen, 320., 64., &mut SingleFace(&face), scratch).unwrap();
        let caret = placed.nodes[1].caret.unwrap();
        let (from, to) = caret.marked.unwrap();
        assert!(caret.anchor_x < from && from < to && to < caret.x);
        scratch.used()
    };
    assert_eq!(used(4096, 3071, 3327, 3839), used(4094, 3070, 3326, 3838));
}

#[test]
fn plain_pens_match_prefix_widths_across_utf8_and_blanks() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s",
        "style":{"width":280,"height":48,"padding":0,"fontSize":17,"letterSpacing":0.75}}]}"#;
    let data = r##"{"s":"AVé \t  ","inuit":{"fields":{"#0":{"caret":8,"anchor":3,"marked":[4,6]}}}}"##;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut bytes = vec![0; 256 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let placed = layout(&screen, 320., 64., &mut SingleFace(&face), scratch).unwrap();
    let caret = placed.nodes[1].caret.unwrap();
    let mut pen = |prefix: &str| SingleFace(&face).measure_styled(&format!("{prefix}\x01"),
        &screen.nodes[1].style, f32::INFINITY, scratch).unwrap().width;
    let before = placed.nodes[1].text.unwrap().pen_before(screen.nodes[1].text, 2);
    assert_eq!(caret.anchor_x, before.unwrap_or_else(|| pen("AV")), "byte 3 is inside é");
    assert_eq!(caret.marked, Some((pen("AVé"), pen("AVé \t"))));
    assert_eq!(caret.x, pen("AVé \t  "));
}

#[test]
fn plain_field_cells_follow_wrapped_spaces() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":6,"height":100,"padding":0,"fontSize":20}}]}"#;
    let mut bytes = vec![0; 256 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(br#"{"s":"  "}"#), 1., scratch).unwrap();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let placed = layout(&screen, 100., 100., &mut SingleFace(&face), scratch).unwrap();
    let field = placed.nodes[1];
    assert_eq!(field.text.unwrap().lines, 2);
    let cells = field.cells();
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[1].top, cells[0].bottom);
    assert_eq!(cells[1].left, 0.);
    assert_eq!(cells[1].right, cells[0].right);
    assert_eq!(inuit_layout::field_hit("  ", cells, cells[0].bottom, 0., cells[1].top), 1);
}
