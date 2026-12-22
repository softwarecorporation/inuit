use inuit::Host;

#[test]
fn marking_bytes_four_to_six_underlines_aleph_not_bet() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"q","style":{"fontSize":24}}]}"#;
    let data = r##"{"q":"abc אב end","inuit":{"fields":{"#0":{"caret":4,"marked":[4,6]}}}}"##;
    let frame = host.frame(ir, data.as_bytes(), 300., 60., 1.).unwrap();
    let laid = frame.layout.nodes[1];
    let aleph = laid.text.unwrap().cells.iter().find(|c| c.start == 4).unwrap();
    let bar = frame.records.iter().find(|r| r.rect[3] == 1. && r.rect[2] > 1.).unwrap();
    assert_eq!(bar.rect[0], (laid.text_origin.0 + aleph.left).round());
    assert_eq!(bar.rect[0] + bar.rect[2], (laid.text_origin.0 + aleph.right).round());

    let data = data.replace("[4,6]", "[0,12]");
    let frame = host.frame(ir, data.as_bytes(), 300., 60., 1.).unwrap();
    assert_eq!(frame.records.iter().filter(|r| r.rect[3] == 1. && r.rect[2] > 1.).count(), 3);
}
