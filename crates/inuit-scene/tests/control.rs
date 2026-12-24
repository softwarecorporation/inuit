use inuit_core::{
    math::Rect,
    read_view_ir,
    scratch::{Full, Scratch},
};
use inuit_layout::layout;
use inuit_scene::{
    control::{Control, Error, Registration, register},
    path::Command,
};
use inuit_text::{Face, SingleFace};

const VIEW: &[u8] = br#"{"version":7,"root":[
 {"kind":"stack","axis":"column","children":[
  {"kind":"button","onClick":"ordinary","style":{"padding":0},"children":[{"kind":"image","src":"path:v1:M 0 0 L 1 1","style":{"width":32,"height":12}}]},
  {"kind":"button","style":{"padding":0},"children":[{"kind":"image","src":"path:v1:M 0 0 L 1 1"}]},
  {"kind":"button","style":{"padding":0},"children":[{"kind":"image","src":"path:v1:M 0 0 L 1 1"}]}
 ]}
]}"#;

struct Meter(f32, i64);

impl Control for Meter {
    fn measure(&self) -> (f32, f32) {
        (self.0, 12.)
    }
    fn press(&mut self) {
        self.1 += 1;
    }
    fn draw<'a>(&self, rect: Rect, scratch: &mut Scratch<'a>) -> Result<&'a [Command], Full> {
        scratch.put_slice(&[
            Command::move_to(0, 0),
            Command::line_to((rect.w * 4.) as i64, self.1),
        ])
    }
}

fn meter(image: u32, control: &mut Meter) -> Registration<'_> {
    Registration {
        image,
        name: "Raise level",
        event: "raise",
        control,
    }
}

#[test]
fn identical_sources_and_actions_dispatch_by_node_and_preserve_ordinary_paths() {
    let mut storage = [0; 65536];
    let mut scratch = Scratch::new(&mut storage);
    let screen = read_view_ir(VIEW, None, 1., &mut scratch).unwrap();
    let (mut first, mut second) = (Meter(20., 5), Meter(28., 9));
    let mut entries = [
        meter(screen.paths[1].0, &mut second),
        meter(screen.paths[0].0, &mut first),
    ];
    let mut registered = register(&screen, &mut entries, &mut scratch).unwrap();
    let face = Face::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf"),
        0,
        400,
    )
    .unwrap();
    let laid = layout(
        registered.screen(),
        100.,
        100.,
        &mut SingleFace(&face),
        &mut scratch,
    )
    .unwrap();
    let tap = |n: usize| {
        let rect = laid.nodes[screen.paths[n].0 as usize].rect;
        (rect.x + 1., rect.y + 1.)
    };
    let (x, y) = tap(1);
    assert!(registered.press(&laid, x, y));
    let (x, y) = tap(2);
    assert_eq!(
        laid.hit_pressable(registered.screen(), x, y),
        Some(screen.nodes[screen.paths[2].0 as usize].parent)
    );
    assert!(!registered.press(&laid, x, y));
    let frame = registered.draw(&laid, &mut scratch).unwrap();
    assert_eq!(frame.paths[0].1[1], Command::line_to(80, 5));
    assert_eq!(frame.paths[1].1[1], Command::line_to(112, 10));
    assert_eq!(frame.paths[2], screen.paths[2]);
    assert_eq!(screen.paths[0].1, screen.paths[1].1);
    assert!(
        screen.nodes[screen.nodes[screen.paths[0].0 as usize].parent as usize]
            .event
            .is_empty()
    );
}

#[test]
fn invalid_registrations_and_short_storage_are_explicit() {
    let mut storage = [0; 65536];
    let mut scratch = Scratch::new(&mut storage);
    let screen = read_view_ir(VIEW, None, 1., &mut scratch).unwrap();
    let id = screen.paths[0].0;
    let mut valid = Meter(10., 1);
    let mut duplicate = Meter(12., 2);
    let mut entries = [meter(id, &mut valid), meter(id, &mut duplicate)];
    assert_eq!(
        register(&screen, &mut entries, &mut scratch).err(),
        Some(Error::Invalid(id))
    );
    for (image, width) in [(u32::MAX, 2.), (0, 2.), (id, f32::NAN), (id, -1.)] {
        let mut bad = Meter(width, 0);
        assert_eq!(
            register(&screen, &mut [meter(image, &mut bad)], &mut scratch).err(),
            Some(Error::Invalid(image))
        );
    }
    let mut bytes = [0; 1];
    let padding = bytes.as_ptr().align_offset(align_of_val(screen.nodes));
    let mut empty = Scratch::new(&mut bytes);
    assert_eq!(
        register(&screen, &mut [meter(id, &mut valid)], &mut empty).err(),
        Some(Error::Full(Full {
            needed: padding + size_of_val(screen.nodes)
        }))
    );
}
