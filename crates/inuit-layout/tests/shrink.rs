use inuit_core::{math::Rect, read_view_ir, scratch::Scratch};
use inuit_layout::layout;
use inuit_text::{Face, SingleFace};

fn sizes(axis: &str, children: &str, room: f32) -> Vec<Rect> {
    measured(axis, children, room).0
}

fn measured(axis: &str, children: &str, room: f32) -> (Vec<Rect>, usize) {
    let ir = format!(r#"{{"version":7,"root":[{{"kind":"stack","axis":"{axis}","spacing":8,"children":[{children}]}}]}}"#);
    let mut memory = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut memory);
    let screen = read_view_ir(ir.as_bytes(), None, 1.0, &mut scratch).unwrap();
    assert!(screen.warnings.is_empty(), "{:?}", screen.warnings);
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let start = scratch.used();
    let laid = layout(&screen, room, room, &mut SingleFace(&face), &mut scratch).unwrap();
    assert!(laid.warnings.is_empty(), "{:?}", laid.warnings);
    let used = scratch.used() - start;
    (laid.nodes[2..].iter().map(|n| n.rect).collect(), used)
}

#[test]
fn repeated_shrink_passes_keep_at_most_one_buffer_of_flexible_children() {
    let child = r#"{"kind":"stack","axis":"column","style":{"width":40,"flexShrink":1}}"#;
    let fixed = r#"{"kind":"stack","axis":"column","style":{"width":40}}"#;
    for (count, flexible) in [(1, 1), (2, 2), (4, 4), (8, 8), (9, 9), (17, 9), (32, 32)] {
        let children = (0..count).map(|i| if i < flexible { child } else { fixed }).collect::<Vec<_>>().join(",");
        let gaps = 8 * (count - 1);
        let width = 40 * count + gaps;
        let (rects, shrunk) = measured("row", &children, (width - 10 * flexible) as f32);
        assert_eq!(rects.len(), count);
        assert!(rects[..flexible].iter().all(|r| r.w == 30.0));
        assert!(rects[flexible..].iter().all(|r| r.w == 40.0));
        let (_, fit) = measured("row", &children, width as f32);
        let budget = if flexible <= 8 { 0 } else { flexible * size_of::<[usize; 3]>() + align_of::<usize>() - 1 };
        assert!(shrunk <= fit + budget, "{flexible} of {count}: {shrunk} bytes, exact fit {fit}");
    }
}

#[test]
fn fixed_siblings_do_not_consume_flex_scratch() {
    let fixed = r#"{"kind":"spacer","style":{"width":40}}"#;
    let flexible = r#"{"kind":"spacer","style":{"width":40,"flexShrink":1,"flexGrow":1}}"#;
    let capped = r#"{"kind":"spacer","style":{"width":40,"minWidth":35,"maxWidth":45,"flexShrink":1,"flexGrow":1}}"#;
    let mut children = [fixed; 17];
    children[2] = capped;
    children[15] = flexible;
    let children = children.join(",");
    let width = 17.0 * 40.0 + 16.0 * 8.0;
    let (_, fit) = measured("row", &children, width);
    for sign in [-1.0, 1.0] {
        let (rects, used) = measured("row", &children, width + sign * 20.0);
        for (i, rect) in rects.iter().enumerate() {
            let share = match i { 2 => 5.0, 15 => 15.0, _ => 0.0 };
            assert_eq!(rect.w, 40.0 + sign * share, "child {i}");
        }
        assert_eq!(used, fit);
    }
}

#[test]
fn capped_growth_needs_no_extra_scratch_on_either_side_of_eight_children() {
    for count in [8, 9] {
        let mut children = vec![r#"{"kind":"spacer","style":{"width":10,"flexGrow":1}}"#; count];
        children[0] = r#"{"kind":"spacer","style":{"width":10,"maxWidth":15,"flexGrow":1}}"#;
        let children = children.join(",");
        let gaps = 8 * (count - 1);
        let (_, fit) = measured("row", &children, (10 * count + gaps) as f32);
        let (rects, grown) = measured("row", &children, (15 + 20 * (count - 1) + gaps) as f32);
        assert_eq!(rects[0].w, 15.0);
        assert!(rects[1..].iter().all(|r| r.w == 20.0));
        assert_eq!(grown, fit, "{count} children");
    }
}

#[test]
fn flex_one_grows_and_shrinks_beside_a_fixed_child() {
    let children = r#"{"kind":"stack","axis":"column","style":{"width":80,"flexGrow":1,"flexShrink":1}},
                      {"kind":"stack","axis":"column","style":{"width":40,"flexShrink":0}}"#;
    for room in [108.0, 148.0] {
        let r = sizes("row", children, room);
        assert_eq!((r[0].w, r[1].x, r[1].w), (room - 48.0, room - 40.0, 40.0));
    }
}

#[test]
fn a_column_weights_shrink_by_both_size_and_factor() {
    let r = sizes("column", r#"{"kind":"stack","axis":"row","style":{"height":90,"flexShrink":1}},
                               {"kind":"stack","axis":"row","style":{"height":30,"flexShrink":0.5}}"#, 100.0);
    // The 28 points come from the children in a 90:15 ratio.
    assert_eq!((r[0].h, r[1].h, r[1].bottom()), (66.0, 26.0, 100.0));
}

#[test]
fn a_minimum_passes_the_remaining_shortage_to_the_other_child() {
    let r = sizes("row", r#"{"kind":"stack","axis":"column","style":{"width":80,"minWidth":75,"flexShrink":1}},
                            {"kind":"stack","axis":"column","style":{"width":80,"flexShrink":1}}"#, 128.0);
    assert_eq!((r[0].w, r[1].w), (75.0, 45.0));
}

#[test]
fn a_nested_row_shrinks_again_after_two_siblings_freeze() {
    let r = sizes("row", r#"{"kind":"stack","axis":"column","style":{"width":100,"minWidth":95,"flexShrink":1}},
        {"kind":"stack","axis":"column","style":{"width":12,"flexShrink":0}},
        {"kind":"stack","axis":"column","style":{"width":60,"minWidth":40,"flexShrink":2}},
        {"kind":"stack","axis":"row","spacing":5,"style":{"width":80,"flexShrink":0.5},"children":[
            {"kind":"stack","axis":"column","style":{"width":50,"minWidth":45,"flexShrink":1}},
            {"kind":"stack","axis":"column","style":{"width":40,"flexShrink":1}}]}"#, 236.0);
    // Of the 40 missing points, the first child gives 5, then the third gives 20.
    // The last row gives 15 and must fit its own children into 65 including its gap.
    assert_eq!((r[0].w, r[1].w, r[2].w, r[3].w), (95.0, 12.0, 40.0, 65.0));
    assert_eq!((r[4].x, r[4].w, r[5].x, r[5].w), (171.0, 45.0, 221.0, 15.0));
}

#[test]
fn a_word_keeps_its_width_unless_the_text_allows_truncation() {
    let row = |clamp| sizes("row", &format!(r#"{{"kind":"text","content":"Approval","style":{{"flexShrink":1,"lineClamp":{clamp}}}}},
        {{"kind":"stack","axis":"column","style":{{"width":100,"flexShrink":1}}}}"#), 108.0);
    let full = row(0);
    let cut = row(1);
    assert!(full[0].w > 60.0 && cut[0].w < 50.0);
    assert_eq!(full[0].h, cut[0].h);
    assert!((full[1].right() - 108.0).abs() < 0.01);
    assert!((cut[1].right() - 108.0).abs() < 0.01);
}
