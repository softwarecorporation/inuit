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
fn opposite_turns_keep_the_caret_at_the_shared_pivot() {
    let ir = br#"{"version":7,"root":[
        {"kind":"stack","axis":"overlay","style":{"width":48,"height":20,"marginLeft":8,"marginTop":8,
            "rotate":-60,"overflowHidden":true,"classes":["origin-top-left"]},"children":[
            {"kind":"input","bind":"query","style":{"id":"query","width":48,"height":20,"padding":0,
                "cornerRadius":0,"fontSize":12,"lineHeight":20,"rotate":60,"classes":["origin-top-left"]}}
        ]}
    ]}"#;
    let mut host = host();
    let mut fields = Fields::new();
    let mut context = json!({"query":"abc"});
    let data = context.to_string();
    let frame = host.frame(ir, data.as_bytes(), 64., 48., 1.).unwrap();
    assert!(fields.focus(&frame, 8., 8.));
    fields.bind(&mut context);
    assert_eq!(context["inuit"]["fields"]["query"]["caret"], 0);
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

#[test]
fn short_field_clips_its_own_caret_before_the_scroll_clip() {
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    // Spaces leave only the green field, the selection tint and the red bar.
    let data = br#"{"s":"      ","inuit":{"fields":{"q":{"caret":4,"anchor":2}}}}"#;
    for (outer, inner) in [(25, -15), (90, -90)] {
        let ir = json!({"version":7,"root":[
            {"kind":"scroll","axis":"column","style":{"width":100,"height":80},"children":[
                {"kind":"stack","axis":"column","style":{"height":30},"children":[]},
                {"kind":"stack","axis":"column","style":{"width":100,"height":12,
                    "rotate":outer,"scaleX":1.5,"scaleY":2},"children":[
                    {"kind":"input","multiline":true,"bind":"s","style":{"id":"q","width":100,
                        "height":12,"cornerRadius":0,"padding":0,"fontSize":20,"rotate":inner,
                        "scaleY":2,"foregroundColor":"#ff0000","backgroundColor":"#00ff00"}}
                ]}
            ]}
        ]}).to_string();
        let frame = host.frame(ir.as_bytes(), data, 140., 120., 1.).unwrap();
        let index = frame.screen.find("q").unwrap();
        let pixels = inuit::software(&frame);
        let mut bounds = [140, 120, 0, 0];
        for (i, pixel) in pixels.chunks_exact(4).enumerate() {
            let (x, y) = (i % 140, i / 140);
            let painted = pixel[0] < 128;
            assert_eq!(frame.hit(x as f32 + 0.5, y as f32 + 0.5) == Some(index), painted, "{x},{y}");
            if painted {
                let [l, t, r, b] = bounds;
                bounds = [l.min(x), t.min(y), r.max(x + 1), b.max(y + 1)];
            }
            if outer == 90 {
                let color = match (x, y) {
                    (0..46, 18..54) => [0, 192, 63],
                    (46..48, 18..54) => [0, 0, 255],
                    (48..100, 18..54) => [0, 255, 0],
                    _ => [255; 3],
                };
                assert_eq!(pixel[..3], color);
            }
        }
        let tree = tree_json(&frame);
        let input = tree["accessibility"].as_array().unwrap().iter().find(|c| c["key"] == "q").unwrap();
        let [l, t, r, b] = bounds;
        assert_eq!(input["rect"], json!([l, t, r - l, b - t].map(|v| v as f32)));
        if outer == 90 {
            let caret = &tree["elements"][index as usize]["caret"];
            assert_eq!(caret["selection"], json!([0., 18., 46., 36.]));
            assert_eq!(caret_rect(&frame), Some((46., 18., 2., 36.)));
            assert_eq!(caret["rect"], json!([46., 18., 2., 36.]));
            let mut fields = Fields::new();
            assert!(fields.focus(&frame, 46.5, 36.5));
            let mut context = json!({});
            fields.bind(&mut context);
            assert_eq!(context["inuit"]["fields"]["q"]["caret"], 4);
        }
    }
}
