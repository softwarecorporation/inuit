use inuit::{Host, ScreenFrames};
use inuit_window::{Frames, Input, Key};

#[test]
fn up_after_immediate_input_uses_the_new_rows() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let host = Host::new(font.to_vec(), 0).unwrap();
    let mut screen = ScreenFrames::new(host, "textarea #notes bind=notes w-60 h-24\n", br#"{"notes":""}"#).unwrap();
    screen.frame(240., 100., 1., &[], &mut |_| {}).unwrap();
    screen.apply(&Input::Text("a\na".into())).unwrap();
    assert_eq!(Frames::field(&screen).unwrap().caret, 3);
    screen.apply(&Input::Key(Key::Up)).unwrap();
    assert_eq!(Frames::field(&screen).unwrap().caret, 1);
}
