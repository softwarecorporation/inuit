use inuit::{FrameError, Host};

#[test]
fn frame_checks_size_before_reading_the_screen() {
    let mut host = Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
    for (width, height, scale) in [
        (f32::NAN, 844., 2.),
        (390., f32::INFINITY, 2.),
        (f32::INFINITY, 844., 1.),
        (0., 844., 2.),
        (-390., 844., 2.),
        (390., 844., 0.),
        (390., 844., -1.),
    ] {
        let result = host.frame(b"", b"", width, height, scale);
        assert!(matches!(result, Err(FrameError::Size)), "{width} by {height} at {scale}: {:?}", result.err());
    }
    assert!(matches!(host.frame(b"", b"", 390., 844., 2.), Err(FrameError::Read(_))));
}
