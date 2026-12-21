//! Layout against a real font. The font is Arial from the machine the tests
//! run on, and the tests do nothing where it is not installed.

use inuit_core::scratch::Scratch;
use inuit_core::{read_view_ir, Screen};
use inuit_layout::{layout, WarningKind};
use inuit_text::{Face, SingleFace};

type Laid = (Screen<'static>, inuit_layout::Layout<'static>);

fn leak(bytes: Vec<u8>) -> &'static mut [u8] {
    Box::leak(bytes.into_boxed_slice())
}

fn text() -> &'static [u8] {
    leak(std::fs::read("/System/Library/Fonts/Supplemental/Arial.ttf").unwrap())
}

fn laid(ir: &str, context: &str, width: f32, height: f32) -> Option<Laid> {
    if std::fs::metadata("/System/Library/Fonts/Supplemental/Arial.ttf").is_err() {
        return None;
    }
    let face = Box::leak(Box::new(Face::new(text(), 0, 400).unwrap()));
    let scratch = Box::leak(Box::new(Scratch::new(leak(vec![0u8; 256 * 1024]))));
    let screen = read_view_ir(leak(ir.as_bytes().to_vec()), Some(leak(context.as_bytes().to_vec())), 1.0, scratch).unwrap();
    let layout = layout(&screen, width, height, &mut SingleFace(face), scratch).unwrap();
    Some((screen, layout))
}

const KEYCAP: &str = r##"{"version":7,"root":[{"kind":"if","condition":"selected","thenChildren":[{"kind":"stack","axis":"row","alignItems":"center","justifyContent":"center","style":{"backgroundColor":"#e4e4e7","cornerRadius":4.0},"children":[{"kind":"text","content":"","bind":"title","style":{"fontSize":12.0,"foregroundColor":"#18181b"}}]}],"elseChildren":[{"kind":"stack","axis":"row","alignItems":"center","justifyContent":"center","style":{"backgroundColor":"#414147","cornerRadius":4.0},"children":[{"kind":"text","content":"","bind":"title","style":{"fontSize":12.0,"foregroundColor":"#ededf0"}}]}]}]}"##;

#[test]
fn the_keycap_fills_its_viewport_and_its_text_is_centred() {
    let Some((screen, layout)) = laid(KEYCAP, r#"{"selected":true,"title":"Ctrl"}"#, 64.0, 24.0) else { return };
    assert_eq!(layout.nodes[0].rect.w, 64.0);
    let stack = layout.nodes[1].rect;
    assert_eq!((stack.x, stack.y, stack.w, stack.h), (0.0, 0.0, 64.0, 24.0));
    let text = layout.nodes[2];
    let width = text.text.unwrap().width;
    assert!(width > 18.0 && width < 30.0, "{width}");
    assert!((text.rect.x - (64.0 - width) / 2.0).abs() < 0.01, "{:?}", text.rect);
    let height = text.rect.h;
    assert!((text.rect.y - (24.0 - height) / 2.0).abs() < 0.01, "{:?}", text.rect);
    assert!(layout.warnings.is_empty(), "{:?}", layout.warnings);
    assert_eq!(screen.find("screen/#0"), None);
}

#[test]
fn a_column_stacks_stretched_children_with_a_gap() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"column","spacing":8.0,"style":{"padding":20.0},"children":[{"kind":"text","content":"One"},{"kind":"text","content":"Two"}]}]}"##;
    let Some((_, layout)) = laid(ir, "{}", 390.0, 200.0) else { return };
    let first = layout.nodes[2].rect;
    let second = layout.nodes[3].rect;
    assert_eq!((first.x, first.w), (20.0, 350.0));
    assert_eq!((second.x, second.w), (20.0, 350.0));
    assert!((second.y - first.bottom() - 8.0).abs() < 0.01, "{first:?} {second:?}");
    assert!((first.h - 19.6).abs() < 1.5, "{first:?}");
}

#[test]
fn a_spacer_pushes_the_tag_to_the_right_edge_of_a_row() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":12.0,"style":{"padding":16.0},"children":[{"kind":"text","content":"Lake trail"},{"kind":"spacer"},{"kind":"text","content":"day_hike"}]}]}"##;
    let Some((_, layout)) = laid(ir, "{}", 350.0, 60.0) else { return };
    let label = layout.nodes[2].rect;
    let spacer = layout.nodes[3].rect;
    let tag = layout.nodes[4].rect;
    assert_eq!(label.x, 16.0);
    assert!((tag.right() - 334.0).abs() < 0.01, "{tag:?}");
    assert!((spacer.x - label.right() - 12.0).abs() < 0.01 && spacer.w > 100.0, "{spacer:?}");
}

#[test]
fn text_that_cannot_fit_is_reported_and_a_press_finds_its_button() {
    let ir = r##"{"version":7,"root":[{"kind":"button","label":"Ridge map","onClick":"choose:1","style":{"width":20.0,"height":20.0}}]}"##;
    let Some((screen, layout)) = laid(ir, "{}", 100.0, 100.0) else { return };
    assert_eq!(layout.nodes[1].rect.w, 20.0);
    assert!(layout.warnings.iter().any(|w| w.node == 2 && w.kind == WarningKind::TextWiderThanBox), "{:?}", layout.warnings);
    let hit = layout.hit_pressable(&screen, 10.0, 10.0).unwrap();
    assert_eq!(hit, 1);
    assert_eq!(screen.node(hit).unwrap().event, "choose:1");
    assert_eq!(layout.hit(150.0, 10.0), None);
}

#[test]
fn a_box_that_cuts_its_content_off_confines_what_is_inside() {
    let ir = r##"{"version":7,"root":[{"kind":"scroll","axis":"column","style":{"height":30.0},"children":[{"kind":"text","content":"Line one"},{"kind":"text","content":"Line two"},{"kind":"text","content":"Line three"}]}]}"##;
    let Some((_, layout)) = laid(ir, "{}", 200.0, 400.0) else { return };
    let scroll = layout.nodes[1];
    assert_eq!(scroll.rect.h, 30.0);
    assert_eq!(scroll.clip, Some(scroll.rect));
    let third = layout.nodes[4];
    assert!(third.rect.y > 30.0, "{:?}", third.rect);
    assert_eq!(third.clip, Some(scroll.rect));
    assert!(!layout.warnings.iter().any(|w| w.kind == WarningKind::Overflows), "{:?}", layout.warnings);
}

#[test]
fn text_in_a_row_wraps_to_the_room_left_in_the_row() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":8.0,"style":{"padding":10.0},"children":[{"kind":"text","content":"Favicon"},{"kind":"text","content":"A long line of text that cannot fit beside the first text and must wrap."}]}]}"##;
    let Some((_, layout)) = laid(ir, "{}", 300.0, 200.0) else { return };
    let first = layout.nodes[2].rect;
    let second = layout.nodes[3].rect;
    assert!((first.w - 59.5).abs() < 3.0, "the first text keeps its own width: {first:?}");
    assert!(second.w > 200.0 && second.w <= 280.0 - first.w - 8.0 + 0.01, "{second:?}");
    let lines = layout.nodes[3].text.map_or(0, |text| text.lines);
    assert!(lines > 1, "the second text wraps inside the row: {lines} lines");
}

#[test]
fn a_row_that_wraps_continues_on_a_second_line() {
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"row","spacing":4.0,"style":{"flexWrap":true,"padding":0.0},"children":[{"kind":"stack","axis":"column","style":{"width":120.0,"height":20.0},"children":[]},{"kind":"stack","axis":"column","style":{"width":120.0,"height":30.0},"children":[]},{"kind":"stack","axis":"column","style":{"width":100.0,"height":10.0},"children":[]}]}]}"##;
    let Some((_, layout)) = laid(ir, "{}", 260.0, 200.0) else { return };
    assert_eq!(layout.nodes[0].rect.h, 200.0, "the screen keeps its own height");
    assert_eq!((layout.nodes[2].rect.x, layout.nodes[2].rect.y), (0.0, 0.0));
    assert_eq!((layout.nodes[3].rect.x, layout.nodes[3].rect.y), (124.0, 0.0));
    assert_eq!((layout.nodes[4].rect.x, layout.nodes[4].rect.y), (0.0, 34.0), "the third child starts the second line");
    assert!(layout.warnings.iter().all(|w| w.kind != WarningKind::Overflows), "{:?}", layout.warnings);
}
