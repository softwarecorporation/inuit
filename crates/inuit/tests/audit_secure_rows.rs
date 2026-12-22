use inuit::{Fields, Host};

#[test]
fn tapping_the_start_of_a_secure_textarea_selects_the_start() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,"secure":true}]}"#;
    let frame = host.frame(ir, br#"{"s":"abc"}"#, 200., 60., 1.).unwrap();
    let (x, y) = frame.layout.nodes[1].text_origin;
    let mut fields = Fields::new();
    fields.focus(&frame, x, y + 8.);
    assert_eq!(fields.field().unwrap().caret, 0);
}

#[test]
fn masked_taps_snap_to_the_smiley_and_combining_letter() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,"secure":true}]}"#;
    let frame = host.frame(ir, br#"{"s":"\ud83d\ude00e\u0301a"}"#, 200., 60., 1.).unwrap();
    assert_eq!(frame.screen.nodes[1].text, "•••••");
    let laid = frame.layout.nodes[1];
    let (x, y) = laid.text_origin;
    let mut fields = Fields::new();
    for (bullet, units) in [(1, 0), (2, 2), (3, 2), (4, 4)] {
        fields.focus(&frame, x + laid.cells()[bullet].left, y + 8.);
        assert_eq!(fields.field().unwrap().caret, units, "bullet {bullet}");
    }
}
