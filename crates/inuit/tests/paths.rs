//! Every node of a screen has a key and a path of its own, and a node keeps
//! the path it had when that path was already its own.

use inuit::{Host, tree_json};
use serde_json::{Value, json};

/// The keys and paths of every node of a screen but its root.
fn keys(template: &str, data: &[u8]) -> Vec<(String, String)> {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit(template).unwrap();
    let frame = host.frame(ir.as_bytes(), data, 400.0, 500.0, 1.0).unwrap();
    tree_json(&frame)["elements"].as_array().unwrap().iter().skip(1)
        .map(|element| (element["key"].as_str().unwrap().to_owned(), element["path"].as_str().unwrap().to_owned()))
        .collect()
}

/// The keys and paths of the children of the root of a screen, and of no
/// deeper node.
fn own(template: &str, data: &[u8]) -> Vec<(String, String)> {
    keys(template, data).into_iter().filter(|(_, path)| path.matches('/').count() == 2).collect()
}

#[test]
fn every_child_of_a_loop_whose_body_has_several_children_has_a_key_of_its_own() {
    let template = "div\n  for row in {rows}\n    span\n      \"{row.label}\"\n    button @click=\"pick\"\n      \"Open\"\n";
    let keys = own(template, br#"{"rows":[{"label":"One"},{"label":"Two"}]}"#);
    assert_eq!(
        keys,
        [
            ("rows[0].#0".to_owned(), "screen/#0/rows[0].#0".to_owned()),
            ("rows[0].#1".to_owned(), "screen/#0/rows[0].#1".to_owned()),
            ("rows[1].#0".to_owned(), "screen/#0/rows[1].#0".to_owned()),
            ("rows[1].#1".to_owned(), "screen/#0/rows[1].#1".to_owned()),
        ],
        "each child is named from the item of its turn and its own place in the body"
    );
    // A loop inside such a body goes on from there.
    let template = "div\n  for group in {groups}\n    span\n      \"{group.name}\"\n    for item in {group.items}\n      span\n        \"{item}\"\n    spacer\n";
    let keys = own(template, br#"{"groups":[{"name":"a","items":["x","y"]}]}"#);
    assert_eq!(
        keys,
        [
            ("groups[0].#0".to_owned(), "screen/#0/groups[0].#0".to_owned()),
            ("groups[0].items[0]".to_owned(), "screen/#0/groups[0].items[0]".to_owned()),
            ("groups[0].items[1]".to_owned(), "screen/#0/groups[0].items[1]".to_owned()),
            ("groups[0].#2".to_owned(), "screen/#0/groups[0].#2".to_owned()),
        ],
        "the only child of the body of a loop inside a loop is named from where its list lies, as its item was"
    );
}

#[test]
fn a_conditional_leaves_each_child_a_name_that_no_sibling_has() {
    let template = "div\n  span\n    \"first\"\n  if {on}\n    span\n      \"a\"\n    span\n      \"b\"\n  span\n    \"last\"\n  button #save @click=\"save\"\n    \"Save\"\n  if {on}\n    span\n      \"c\"\n";
    assert_eq!(
        own(template, br#"{"on":true}"#),
        [
            ("#0".to_owned(), "screen/#0/#0".to_owned()),
            ("#1.#0".to_owned(), "screen/#0/#1.#0".to_owned()),
            ("#1".to_owned(), "screen/#0/#1".to_owned()),
            ("#2".to_owned(), "screen/#0/#2".to_owned()),
            ("save".to_owned(), "screen/#0/save".to_owned()),
            ("#4.#0".to_owned(), "screen/#0/#4.#0".to_owned()),
        ],
        "a child keeps the name of a direct child at its place until a sibling has that name"
    );
    // With no sibling in the way, the children keep the names they always had.
    let template = "div\n  button #save @click=\"save\"\n    \"Save\"\n  if {on}\n    span\n      \"a\"\n    span\n      \"b\"\n";
    assert_eq!(
        own(template, br#"{"on":true}"#),
        [("save".to_owned(), "screen/#0/save".to_owned()), ("#0".to_owned(), "screen/#0/#0".to_owned()), ("#1".to_owned(), "screen/#0/#1".to_owned())]
    );
    // The only child of a conditional that is the only child of a loop's body takes the name of the item.
    let template = "div\n  for item in {items}\n    if {item.on}\n      span\n        \"{item.name}\"\n";
    assert_eq!(
        own(template, br#"{"items":[{"on":true,"name":"a"},{"on":false,"name":"b"},{"on":true,"name":"c"}]}"#),
        [("items[0]".to_owned(), "screen/#0/items[0]".to_owned()), ("items[2]".to_owned(), "screen/#0/items[2]".to_owned())]
    );
}

#[test]
fn a_loop_in_the_body_of_another_loop_names_its_items_from_where_its_list_lies() {
    // Every group would give its first tag the key `group.tags[0]`.
    let template = "div\n  for group in {groups}\n    for tag in {group.tags}\n      input bind=tag.name\n";
    assert_eq!(
        own(template, br#"{"groups":[{"tags":[{"name":"a"}]},{"tags":[{"name":"b"},{"name":"c"}]}]}"#),
        [
            ("groups[0].tags[0]".to_owned(), "screen/#0/groups[0].tags[0]".to_owned()),
            ("groups[1].tags[0]".to_owned(), "screen/#0/groups[1].tags[0]".to_owned()),
            ("groups[1].tags[1]".to_owned(), "screen/#0/groups[1].tags[1]".to_owned()),
        ]
    );
    // The second cell writes to rows[0].1 but still takes a bracketed key.
    let template = "div\n  for row in {rows}\n    for cell in {row}\n      input bind=cell\n";
    assert_eq!(
        own(template, br#"{"rows":[["a","b"]]}"#),
        [
            ("rows[0][0]".to_owned(), "screen/#0/rows[0][0]".to_owned()),
            ("rows[0][1]".to_owned(), "screen/#0/rows[0][1]".to_owned()),
        ]
    );
    // A list of the context itself, inside a loop, is named from the item of
    // the outer loop.
    let template = "div\n  for group in {groups}\n    for word in {words}\n      span\n        \"{word}\"\n";
    assert_eq!(
        own(template, br#"{"groups":[{},{}],"words":["x","y"]}"#),
        [
            ("groups[0].words[0]".to_owned(), "screen/#0/groups[0].words[0]".to_owned()),
            ("groups[0].words[1]".to_owned(), "screen/#0/groups[0].words[1]".to_owned()),
            ("groups[1].words[0]".to_owned(), "screen/#0/groups[1].words[0]".to_owned()),
            ("groups[1].words[1]".to_owned(), "screen/#0/groups[1].words[1]".to_owned()),
        ]
    );
    // A loop inside a node that each turn of the outer loop has to itself
    // keeps the name of its list, because no other turn can repeat it.
    let template = "div\n  for group in {groups}\n    button\n      for tag in {group.tags}\n        span\n          \"{tag.name}\"\n";
    assert_eq!(
        own(template, br#"{"groups":[{"tags":[{"name":"a"}]},{"tags":[{"name":"b"}]}]}"#),
        [("groups[0]".to_owned(), "screen/#0/groups[0]".to_owned()), ("groups[1]".to_owned(), "screen/#0/groups[1]".to_owned())]
    );
}

#[test]
fn a_conditional_under_a_conditional_names_its_children_from_its_own_name() {
    // Both inner conditionals would choose `#0.#0` for their only child.
    let template = "div\n  span\n    \"first\"\n  if {on}\n    if {on}\n      span\n        \"a\"\n  if {on}\n    if {on}\n      span\n        \"c\"\n";
    assert_eq!(
        own(template, br#"{"on":true}"#),
        [
            ("#0".to_owned(), "screen/#0/#0".to_owned()),
            ("#1.#0.#0".to_owned(), "screen/#0/#1.#0.#0".to_owned()),
            ("#2.#0.#0".to_owned(), "screen/#0/#2.#0.#0".to_owned()),
        ],
        "the second conditional keeps the name chosen for it, and its child starts from that name"
    );
}

#[test]
fn no_two_nodes_of_an_example_screen_share_a_path() {
    let bar = include_str!("../../../examples/bar/bar.inui");
    let screens: &[(&str, &str, &[u8])] = &[
        ("bar results", bar, include_bytes!("../../../examples/bar/results.json")),
        ("bar actions", bar, include_bytes!("../../../examples/bar/actions.json")),
        ("bar answer", bar, include_bytes!("../../../examples/bar/answer.json")),
        ("bar approval", bar, include_bytes!("../../../examples/bar/approval.json")),
        ("bar running", bar, include_bytes!("../../../examples/bar/running.json")),
        ("bar empty", bar, include_bytes!("../../../examples/bar/empty.json")),
        ("companion", include_str!("../../../examples/companion/CompanionScreen.inui"), include_bytes!("../../../examples/companion/context.json")),
        ("panel", include_str!("../../../examples/panel/Panel.inui"), include_bytes!("../../../examples/panel/data.json")),
        ("settings", include_str!("../../../examples/settings/general.inui"), include_bytes!("../../../examples/settings/default.json")),
        ("search", include_str!("../../../examples/field/Search.inui"), include_bytes!("../../../examples/field/context.json")),
    ];
    for (name, template, data) in screens {
        let keys = keys(template, data);
        let mut paths: Vec<&str> = keys.iter().map(|(_, path)| path.as_str()).collect();
        let count = paths.len();
        paths.sort_unstable();
        paths.dedup();
        assert_eq!(paths.len(), count, "{name} has nodes that share a path");
    }
}
