use inuit::Host;

#[test]
fn hit_follows_paint_order_when_an_unrelated_sibling_has_opacity() {
    let ir = br##"{"version":7,"root":[
        {"kind":"stack","axis":"row","alignItems":"start","style":{"width":80,"height":20},"children":[
            {"kind":"button","style":{"id":"overflow","width":80,"height":60,"backgroundColor":"#ff0000"}}
        ]},
        {"kind":"button","style":{"id":"top","width":80,"height":40,"backgroundColor":"#00ff00"}},
        {"kind":"stack","axis":"column","style":{"width":80,"height":20,"opacity":0.5},"children":[]}
    ]}"##;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let frame = host.frame(ir, b"{}", 80.0, 80.0, 1.0).unwrap();

    let overflow = frame.screen.find("overflow").unwrap();
    assert!(frame.layout.nodes[overflow as usize].contains(40.0, 40.0));
    let pixels = inuit::software(&frame);
    let at = (40 * 80 + 40) * 4;
    assert_eq!(&pixels[at..at + 3], &[0, 255, 0]);
    let hit = frame.hit(40.0, 40.0).unwrap();
    assert_eq!(frame.screen.nodes[hit as usize].key, "top");
}
