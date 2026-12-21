//! Rover's command bar and the General section of its Settings, read from
//! their templates and drawn by a host, keep the room and the lines their
//! classes name.

use inuit::Host;
use inuit_scene::op;
use serde_json::Value;

const GEIST: &[u8] = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
const BAR: &str = include_str!("../../../examples/bar/bar.inui");
const GENERAL: &str = include_str!("../../../examples/settings/general.inui");

/// A screen drawn by a host: its element tree in points and its drawing records in device pixels.
struct Drawn {
    tree: Value,
    records: Vec<inuit_scene::DrawRecord>,
}

fn drawn(template: &str, context: &[u8], width: f32, height: f32) -> Drawn {
    let ir = inuit_crepus::lower_for_inuit(template).unwrap();
    let mut host = Host::new(GEIST.to_vec(), 0).unwrap();
    let frame = host.frame(ir.as_bytes(), context, width, height, 2.0).unwrap();
    let warnings = frame.warnings();
    assert!(warnings.is_empty(), "{warnings:?}");
    Drawn { tree: inuit::tree_json(&frame), records: frame.records.to_vec() }
}

fn elements(tree: &Value) -> Vec<&Value> {
    tree["elements"].as_array().unwrap().iter().collect()
}

/// The rectangle of an element, as `x`, `y`, `width` and `height` in points.
fn rect(element: &Value) -> [f32; 4] {
    let mut r = element["rect"].as_array().unwrap().iter().map(|n| n.as_f64().unwrap() as f32);
    [r.next().unwrap(), r.next().unwrap(), r.next().unwrap(), r.next().unwrap()]
}

/// The first element that holds `text`.
fn holding<'a>(tree: &'a Value, text: &str) -> &'a Value {
    elements(tree).into_iter().find(|e| e["text"] == text).unwrap()
}

#[test]
fn a_row_of_the_bar_keeps_a_gap_between_its_title_and_its_keys() {
    let tree = drawn(BAR, include_bytes!("../../../examples/bar/results.json"), 620.0, 520.0).tree;
    // The first row under its heading: a badge, the title `Left Half`, then its keycaps.
    let (x, y, w) = (rect(holding(&tree, "Left Half"))[0], rect(holding(&tree, "Left Half"))[1], rect(holding(&tree, "Left Half"))[2]);
    let key = elements(&tree)
        .into_iter()
        .filter(|e| e["kind"] == "stack" && rect(e)[2] == 48.0 && (rect(e)[1] - y).abs() < 4.0)
        .min_by(|a, b| rect(a)[0].total_cmp(&rect(b)[0]))
        .unwrap();
    assert!((rect(key)[0] - (x + w) - 12.0).abs() < 0.01, "the first keycap starts a gap of 12 points after the title: {} against {}", rect(key)[0], x + w);
}

#[test]
fn the_search_field_is_as_tall_as_its_padding_and_its_line() {
    let tree = drawn(BAR, include_bytes!("../../../examples/bar/results.json"), 620.0, 520.0).tree;
    let field = elements(&tree).into_iter().find(|e| e["key"] == "search").unwrap();
    // `py-2` is 8 points on every side, and `leading-5` makes the line 20 points tall.
    assert!((rect(field)[3] - 36.0).abs() < 0.01, "{:?}", rect(field));
    // So the scroll box under it starts a padding of 16 points below the search
    // field, and one point lower: the border of the box that holds the screen
    // takes a point of its room at the top.
    let body = elements(&tree).into_iter().find(|e| e["key"] == "body").unwrap();
    assert!((rect(body)[1] - 69.0).abs() < 0.01 && (rect(body)[3] - 358.0).abs() < 0.01, "{:?}", rect(body));
}

#[test]
fn an_empty_search_field_shows_the_placeholder_its_data_holds() {
    let tree = drawn(BAR, include_bytes!("../../../examples/bar/empty.json"), 620.0, 520.0).tree;
    let field = elements(&tree).into_iter().find(|e| e["key"] == "search").unwrap();
    assert_eq!(field["text"], "Search for apps and commands…", "the placeholder is bound to the data");
    let tree = drawn(BAR, include_bytes!("../../../examples/bar/actions.json"), 620.0, 520.0).tree;
    let field = elements(&tree).into_iter().find(|e| e["key"] == "search").unwrap();
    assert_eq!(field["text"], "sa", "a query is shown in place of the placeholder");
}

#[test]
fn a_placeholder_is_drawn_in_the_colour_its_class_names() {
    // A colour named for the placeholder is drawn as it is; one that is not
    // named is drawn in the colour of the text at half its strength.
    let screen = drawn("vstack\n  input bind=query :placeholder=\"{hint}\" placeholder:text-[#a6adc8] text-[15px]\n", br#"{"hint":"Search"}"#, 200.0, 60.0);
    let colours: Vec<u32> = screen.records.iter().filter(|record| record.op == op::BLIT).map(|record| record.color).collect();
    assert!(!colours.is_empty() && colours.iter().all(|color| *color == 0xa6adc8ff), "{colours:x?}");
    let plain = drawn("vstack\n  input bind=query :placeholder=\"{hint}\" text-[15px] text-[#a6adc8]\n", br#"{"hint":"Search"}"#, 200.0, 60.0);
    let colours: Vec<u32> = plain.records.iter().filter(|record| record.op == op::BLIT).map(|record| record.color).collect();
    assert!(!colours.is_empty() && colours.iter().all(|color| *color == 0xa6adc87f), "{colours:x?}");
}

#[test]
fn the_third_result_keeps_its_kind_on_the_row() {
    let tree = drawn(BAR, include_bytes!("../../../examples/bar/approval.json"), 620.0, 520.0).tree;
    let title = rect(holding(&tree, "Stuffed eggplants with lentils"));
    let kind = rect(elements(&tree).into_iter().find(|e| e["path"] == "screen/#0/body/rows[3]/#0/#5").unwrap());
    assert!((title[1] + title[3] / 2.0 - kind[1] - kind[3] / 2.0).abs() < 0.01, "{title:?} {kind:?}");
    // One point of that room is the border of the box that holds the screen,
    // which takes its room on the right as on the top.
    assert!((kind[0] + kind[2] - 595.0).abs() < 0.01, "the margin and padding leave 24 points: {kind:?}");
}

#[test]
fn an_approval_row_leaves_deny_the_width_of_its_label() {
    let tree = drawn(BAR, include_bytes!("../../../examples/bar/approval.json"), 620.0, 520.0).tree;
    let at = |path: &str| elements(&tree).into_iter().find(|e| e["path"] == path).unwrap();
    // The row of an approval: a button that grows, and beside it `Deny`.
    let (allow, deny) = (rect(at("screen/#0/body/approvals[0]/#0/#0")), rect(at("screen/#0/body/approvals[0]/#0/#1")));
    let label = rect(holding(&tree, "Deny"));
    assert!((deny[2] - (label[2] + 16.0)).abs() < 0.5 && (deny[3] - (label[3] + 16.0)).abs() < 0.5, "`Deny` is as large as its label and `px-2 py-2`: {deny:?} against {label:?}");
    // One point of that margin is the border of the box that holds the screen,
    // which takes its room on the right as on the top.
    assert!((deny[0] + deny[2] - 607.0).abs() < 0.01, "and it ends the row, inside the 12 points of its margin: {deny:?}");
    assert!((allow[0] + allow[2] + 8.0 - deny[0]).abs() < 0.01, "the button that grows fills the room up to `Deny`: {allow:?}");
}

#[test]
fn the_title_of_a_section_draws_its_rule_on_its_bottom_alone() {
    let screen = drawn(GENERAL, include_bytes!("../../../examples/settings/default.json"), 460.0, 420.0);
    // The title stands in the box that starts where the padding of the page ends.
    let [x, y, w, h] = rect(elements(&screen.tree).into_iter().find(|e| e["kind"] == "stack" && rect(e)[0] == 24.0 && rect(e)[1] == 24.0).unwrap());
    // A line of 24 points, 12 points of padding under it and a rule of one point.
    assert!((h - 37.0).abs() < 0.01, "{x} {y} {w} {h}");
    let box_rect = [x * 2.0, y * 2.0, w * 2.0, h * 2.0];
    let rules: Vec<inuit_scene::DrawRecord> = screen.records.iter().copied().filter(|record| record.op == op::RECT && record.rect == box_rect && record.border > 0.0).collect();
    assert_eq!(rules.len(), 1, "{rules:?}");
    assert_eq!((rules[0].extra, rules[0].border), (0x313244ff, 2.0), "the rule is one point wide and in the colour its class names");
    assert_eq!(rules[0].clip, [x * 2.0, (y + h) * 2.0 - 2.0, w * 2.0, 2.0], "and covers the bottom of the box alone");
}
