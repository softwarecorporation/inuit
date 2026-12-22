use inuit::{Fields, Host, ScreenFrames, caret_rect, tree_json};
use inuit_window::{Frames, Input};
use serde_json::json;

fn host() -> Host {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    Host::new(font.to_vec(), 0).unwrap()
}

#[test]
fn zero_scale_skips_nested_ink_and_hits_but_preserves_the_next_sibling() {
    let ir = br##"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"width":80,"height":40,"scaleX":0},"children":[
            {"kind":"button","style":{"id":"gone","width":80,"height":40,"rotate":90,"backgroundColor":"#ff0000"}}
        ]},
        {"kind":"button","style":{"id":"next","width":80,"height":40,"backgroundColor":"#00ff00"}}
    ]}"##;
    let mut host = host();
    let frame = host.frame(ir, b"{}", 100., 100., 1.).unwrap();
    assert_ne!(frame.hit(40., 20.), frame.screen.find("gone"));
    assert_eq!(frame.hit(40., 60.), frame.screen.find("next"));
    assert!(frame.key_center("gone").is_err());
    let pixels = inuit::software(&frame);
    assert_ne!(&pixels[(20 * 100 + 40) * 4..][..3], &[0, 0, 255]);
    assert_eq!(&pixels[(60 * 100 + 40) * 4..][..3], &[0, 255, 0]);
}

#[test]
fn turned_button_moves_but_its_parent_clip_stays_put() {
    let ir = br#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"width":80,"height":40,"overflowHidden":true},"children":[
            {"kind":"button","onClick":"go","style":{"id":"go","width":80,"height":20,"padding":0,"rotate":90}}
        ]}
    ]}"#;
    let mut host = host();
    let frame = host.frame(ir, b"{}", 100., 100., 1.).unwrap();
    let button = frame.screen.find("go").unwrap();
    assert_eq!(frame.hit(40., 30.), Some(button));
    assert_ne!(frame.hit(10., 10.), Some(button));
    assert_ne!(frame.hit(40., 45.), Some(button));
    let tree = tree_json(&frame);
    let controls = tree["accessibility"].as_array().unwrap();
    let go = controls.iter().find(|c| c["key"] == "go").unwrap();
    assert_eq!(go["rect"], json!([30., 0., 20., 40.]));
}

#[test]
fn scaled_field_in_a_turned_group_maps_a_tap_and_the_caret_both_ways() {
    let ir = br#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"width":200,"height":200,"rotate":90},"children":[
            {"kind":"input","bind":"query","style":{"id":"query","width":100,"height":60,
                "fontSize":20,"scaleX":2,"classes":["origin-top-left"]}}
        ]}
    ]}"#;
    let mut host = host();
    let mut fields = Fields::new();
    let mut context = json!({"query":"mmmm"});
    let data = context.to_string();
    let frame = host.frame(ir, data.as_bytes(), 200., 200., 2.).unwrap();
    let index = frame.screen.find("query").unwrap() as usize;
    let input = frame.layout.nodes[index];
    let after_first = input.text_origin.0 + input.text.unwrap().glyphs[1].x;
    // At 2x display scale the enclosing square is 400 pixels across.
    assert!(fields.focus(&frame, 340., 2. * after_first));
    fields.bind(&mut context);
    assert_eq!(context["inuit"]["fields"]["query"]["caret"], 1);

    let data = context.to_string();
    let frame = host.frame(ir, data.as_bytes(), 200., 200., 2.).unwrap();
    let caret = frame.layout.nodes[index].caret.unwrap();
    let left = 400. - caret.bottom.round();
    let top = 2. * caret.x.round();
    let width = caret.bottom.round() - caret.top.round();
    assert_eq!(caret_rect(&frame), Some((left, top, width, 4.)));
    assert_eq!(frame.key_center("query").unwrap(), [340., 200.]);
    assert_eq!(
        tree_json(&frame)["elements"][index]["caret"]["rect"],
        json!([left / 2., top / 2., width / 2., 2.])
    );
}

#[test]
fn scaled_caret_outside_the_parent_clip_has_no_input_method_rect() {
    let ir = br#"{"version":7,"root":[
        {"kind":"stack","axis":"column","style":{"width":100,"height":60,"overflowHidden":true},"children":[
            {"kind":"input","bind":"query","style":{"id":"query","width":100,"height":60,
                "fontSize":20,"scaleX":4,"classes":["origin-top-left"]}}
        ]}
    ]}"#;
    let mut host = host();
    let mut fields = Fields::new();
    let mut context = json!({"query":"mmm"});
    let data = context.to_string();
    let frame = host.frame(ir, data.as_bytes(), 400., 100., 1.).unwrap();
    fields.focus_key(&frame, "query").unwrap();
    fields.bind(&mut context);
    let data = context.to_string();
    let frame = host.frame(ir, data.as_bytes(), 400., 100., 1.).unwrap();
    let index = frame.screen.find("query").unwrap() as usize;
    let x = frame.layout.nodes[index].caret.unwrap().x;
    assert!(x < 100. && x * 4. > 100.);
    assert_eq!(caret_rect(&frame), None);
}

#[test]
fn horizontal_drag_scrolls_a_turned_column_at_its_visible_position() {
    let ir = br#"{"version":7,"root":[
        {"kind":"scroll","axis":"column","style":{"width":80,"height":40,"rotate":90},"children":[
            {"kind":"button","style":{"id":"first","width":80,"height":40}},
            {"kind":"button","style":{"id":"second","width":80,"height":40}}
        ]}
    ]}"#;
    let mut screen = ScreenFrames::from_ir(host(), ir.to_vec(), b"{}").unwrap();
    let input = Input::FingerScroll {
        x: 40.,
        y: 50.,
        dx: -40.,
        dy: 0.,
    };
    screen.frame(100., 100., 1., &[input], &mut |_| {}).unwrap();
    let second = screen
        .accessibility()
        .iter()
        .find(|control| control.path.ends_with("/second"))
        .unwrap();
    assert_eq!(second.rect, [20., 0., 40., 60.]);
}
