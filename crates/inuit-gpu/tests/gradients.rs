//! The same input feeds every backend, even on a host with no graphics device.
use inuit_scene::{op, split_effects};

#[test]
fn crepus_directions_resolve_against_the_scaled_box() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    for (direction, points) in [
        ("r", [0., 0., 80., 0.]),
        ("l", [80., 0., 0., 0.]),
        ("t", [0., 40., 0., 0.]),
        ("b", [0., 0., 0., 40.]),
        ("br", [0., 0., 80., 40.]),
        ("tr", [0., 40., 80., 0.]),
        ("bl", [80., 0., 0., 40.]),
        ("tl", [80., 40., 0., 0.]),
    ] {
        let template = format!("div w-[40px] h-[20px] rounded-lg rounded-bl-none bg-gradient-to-{direction} from-blue-500 to-[#ffeedd80]\n");
        let ir = inuit_crepus::lower_for_inuit(&template).unwrap();
        let frame = host.frame(ir.as_bytes(), b"{}", 64., 32., 2.).unwrap();
        let (draws, table) = split_effects(frame.records);
        let draw = draws.iter().find(|r| r.op == op::EFFECT).unwrap();
        assert_eq!(draw.detail, [16., 16., 16., 0.]);
        let entry = table[draw.color as usize].effect();
        assert_eq!(&entry.parameters[..4], &points.map(f32::to_bits));
        assert_eq!(&entry.parameters[4..], &[0x2b7fffff, 0xffeedd80, 0, 0]);
        assert_eq!(entry.pictures, [0, 0]);
    }
}
