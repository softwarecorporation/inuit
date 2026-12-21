use inuit::Host;

#[test]
fn literal_sizes_keep_the_same_view_ir() {
    let ir = inuit_crepus::lower_for_inuit("div h-[17px] w-[43px]\n").unwrap();
    assert_eq!(ir, r#"{"producer":"inuit-crepus","root":[{"alignItems":"stretch","axis":"column","children":[],"kind":"stack","style":{"classes":["h-[17px]","w-[43px]"],"height":17.0,"width":43.0}}],"version":7}"#);
}

#[test]
fn each_box_takes_its_size_from_its_own_row() {
    let template = "vstack items-start\n  for row in {rows}\n    div h-[{row.height}px] w-[{row.width}px]\n";
    let ir = inuit_crepus::lower_for_inuit(template).unwrap();
    let data = br#"{"rows":[{"width":40,"height":12},{"width":25},{"width":60,"height":18}]}"#;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();

    for scale in [1.0, 2.0] {
        let frame = host.frame(ir.as_bytes(), data, 100.0, 100.0, scale).unwrap();
        for (key, y, width, height) in [
            ("rows[0]", 0.0, 40.0, 12.0),
            ("rows[1]", 12.0, 25.0, 0.0),
            ("rows[2]", 12.0, 60.0, 18.0),
        ] {
            let index = frame.screen.nodes.iter().position(|node| node.key == key).unwrap();
            let rect = frame.layout.nodes[index].rect;
            assert_eq!(
                [rect.x, rect.y, rect.w, rect.h],
                [0.0, y * scale, width * scale, height * scale],
                "{key} at {scale}x"
            );
        }
    }
}
