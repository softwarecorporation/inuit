use inuit::Host;

#[test]
fn the_nearest_object_receives_the_tap_on_each_side_of_the_crossing() {
    let mut host = Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    let fixture = include_str!("../../../examples/effects/mesh.v7.json");
    for angle in [0, 90] {
        let ir = fixture.replace(
            "\"cornerRadius\":16",
            &format!("\"rotate\":{angle},\"cornerRadius\":16"),
        );
        let frame = host.frame(ir.as_bytes(), b"{}", 160., 140., 1.).unwrap();
        let pixels = inuit::software(&frame);
        for (offset, key, bgr) in [
            (-20, "port", [71, 82, 236]),
            (20, "starboard", [176, 232, 255]),
        ] {
            let (x, y) = if angle == 0 {
                (80 + offset, 70)
            } else {
                (80, 70 + offset)
            };
            let at = (y * 160 + x) as usize * 4;
            assert_eq!(&pixels[at..at + 3], &bgr);
            let id = frame.hit(x as f32, y as f32).unwrap();
            assert_eq!(frame.screen.node(id).unwrap().event, key);
            let [u, v] = frame.key_center(key).unwrap();
            assert_eq!(frame.hit(u, v), Some(id));
        }
    }
}

#[test]
fn crepus_keeps_the_camera_and_object_geometry() {
    let mut host = Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    let ir =
        inuit_crepus::lower_for_inuit(include_str!("../../../examples/effects/mesh.inui")).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 320., 280., 1.).unwrap();
    assert_eq!(frame.hit(120., 140.), frame.screen.find("port"));
    assert_eq!(frame.hit(200., 140.), frame.screen.find("starboard"));
    assert_ne!(frame.hit(32., 44.), frame.screen.find("port"));
}

#[test]
fn a_face_clipped_after_focus_does_not_receive_queued_presses() {
    use inuit_window::{Frames, Input, Key};
    use std::{cell::RefCell, rc::Rc};

    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let fixture = include_bytes!("../../../examples/effects/mesh.v7.json");
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut app = inuit::ScreenFrames::from_ir(Host::new(font.to_vec(), 0).unwrap(), fixture.to_vec(), b"{}")
        .unwrap()
        .on_event(move |line| {
            let event: serde_json::Value = serde_json::from_str(line).unwrap();
            if let Some(name) = event["event"].as_str() {
                log.borrow_mut().push(name.to_owned());
            }
        });
    let enter = Input::Key(Key::Enter);
    app.frame(160., 140., 1., &[Input::Key(Key::BackTab)], &mut |_| {}).unwrap();
    assert!(app.accessibility()[1].focused);
    let press = app.accessibility()[1].activate.clone();
    press();
    app.apply(&enter).unwrap();
    app.handle().activate("starboard");
    app.frame(160., 32., 1., &[enter], &mut |_| {}).unwrap();
    assert_eq!(app.accessibility()[1].rect, [0.; 4]);
    assert!(app.accessibility()[0].rect[3] > 0.);
    assert!(events.borrow().is_empty(), "{:?}", events.borrow());

    app.frame(160., 32., 1., &[Input::Key(Key::Tab), Input::Key(Key::Enter)], &mut |_| {}).unwrap();
    assert_eq!(events.take(), ["port"]);
}
