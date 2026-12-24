//! Keep both renderers in one test because `choose` affects the whole process.
#![cfg(feature = "rust-way")]

use inuit::{Host, software};
use inuit_inaug::{PathCommand as C, Way, choose, path_edge_room, path_extent, path_radius};

fn draw(way: Way, classes: &str, scale: f32) -> Vec<u8> {
    choose(way);
    let ir = format!(
        r##"{{"version":7,"root":[{{"kind":"image",
        "src":"path:v1:M 2 2 L 18 2 Q 18 18 10 18 C 6 18 2 14 2 2 Z M 7 5 L 12 5 L 9 11",
        "style":{{"width":20,"height":20,"foregroundColor":"#ff0000","classes":[{classes}]}}}}]}}"##
    );
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    software(&host.frame(ir.as_bytes(), b"{}", 20., 20., scale).unwrap())
}

#[test]
fn path_image_geometry_matches_rust() {
    choose(Way::Built);
    if path_edge_room(&[]).is_none() {
        assert_ne!(option_env!("INUIT_INAUGURATION"), Some("required"));
        return;
    }
    let commands = [
        C::move_to(0, 0),
        C::line_to(4, 8),
        C::quadratic_to([0, 4], [8, 8]),
        C::cubic_to([4, 0], [0, 8], [8, 4]),
        C::close(),
        C::move_to(1, 1),
    ];
    for (n, room) in [0, 1, 2, 18, 34, 35, 36].into_iter().enumerate() {
        assert_eq!(path_edge_room(&commands[..n]), Some(room));
    }
    for (width, radius) in [
        (0.24, 0),
        (0.25, 1),
        (8192., 16384),
        (8192.25, 0),
        (-1., 0),
        (f32::INFINITY, 0),
        (f32::NAN, 0),
    ] {
        assert_eq!(path_radius(width, 1.), Some(radius), "width {width}");
    }
    for n in 0..=4096 {
        let half = n as f32 + 0.5;
        for (length, expected) in [
            (half.next_down(), n),
            (half, n + 1),
            (half.next_up(), n + 1),
        ] {
            assert_eq!(
                path_extent(length),
                Some(expected.clamp(1, 4096)),
                "length {length}"
            );
        }
    }
    for length in [f32::NEG_INFINITY, -1., 0., f32::NAN] {
        assert_eq!(path_extent(length), Some(1));
    }
    assert_eq!(path_extent(f32::INFINITY), Some(4096));
    choose(Way::Rust);
    assert_eq!(path_extent(1.), None);
    assert_eq!(path_edge_room(&commands), None);
    assert_eq!(path_radius(1., 1.), None);
    for scale in [1., 1.5, 2.] {
        let fill = draw(Way::Rust, "", scale);
        assert!(draw(Way::Built, "", scale) == fill);
        for classes in [
            r#""[fill-rule:evenodd]""#,
            r#""[stroke-width:1.25px]","[stroke-width:0px]","[stroke-width:99999px]""#,
        ] {
            let expected = draw(Way::Rust, classes, scale);
            assert!(
                expected != fill,
                "{classes} did not change the fill at {scale}"
            );
            assert!(
                draw(Way::Built, classes, scale) == expected,
                "{classes} at {scale}"
            );
        }
    }
}
