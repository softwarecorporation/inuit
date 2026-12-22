use inuit_core::{read_view_ir, scratch::Scratch};
use inuit_layout::layout;
use inuit_text::{Face, SingleFace};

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
