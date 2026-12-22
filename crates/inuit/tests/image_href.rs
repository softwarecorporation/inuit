use inuit::{Host, software};
use inuit_crepus::lower_for_inuit;

fn host() -> Host {
    let mut host = Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    host.set_folder(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/pictures"
    ));
    host
}

#[test]
fn both_forms_switch_between_files_and_masks_without_changing_ir() {
    let mut live = host();
    let asset = br#"{"photo":"sixteen.png"}"#;
    let path = include_bytes!("../../../examples/pictures/path.json");
    let mut expected = Vec::new();
    for source in [
        include_str!("../../../examples/pictures/Href.inui"),
        include_str!("../../../examples/pictures/HrefMarkup.inui"),
    ] {
        let ir = lower_for_inuit(source).unwrap();
        let control = lower_for_inuit(&source.replace("href=", "src=")).unwrap();
        let reference = software(
            &host()
                .frame(control.as_bytes(), asset, 336., 120., 1.)
                .unwrap(),
        );
        for data in [asset.as_slice(), path.as_slice(), asset.as_slice()] {
            let frame = live.frame(ir.as_bytes(), data, 336., 120., 1.).unwrap();
            let pixels = software(&frame);
            if data == asset {
                assert!(pixels == reference);
                assert!(frame.images.len() >= 3);
            } else {
                assert!(pixels != reference);
                let sample = |x: usize, y: usize| &pixels[(y * 336 + x) * 4..][..3];
                assert_eq!(sample(141, 28), [0x5a, 0x3f, 0x14]);
                assert_eq!(sample(165, 100), [0xee, 0xf2, 0xf2]);
                if !expected.is_empty() {
                    assert!(pixels == expected);
                }
                expected = pixels;
            }
        }
    }
}

#[test]
fn equal_bounds_do_not_hide_changed_coverage() {
    let mut host = host();
    let ir = lower_for_inuit("image href={icon} w-[12px] h-[12px] text-[#ff0000]").unwrap();
    #[cfg(target_os = "macos")]
    let metal = inuit_gpu::Renderer::new().ok();
    #[cfg(target_os = "macos")]
    if std::env::var_os("INUIT_REQUIRE_METAL").is_some() {
        assert!(metal.is_some());
    }
    for scale in [1., 1.5, 2.] {
        let side = (16. * scale) as usize;
        for right in [false, true, false] {
            let data = if right {
                r#"{"icon":"path:v1:M 0 0 L 12 0 L 12 12 Z"}"#
            } else {
                r#"{"icon":"path:v1:M 0 0 L 12 0 L 0 12 Z"}"#
            };
            let frame = host
                .frame(ir.as_bytes(), data.as_bytes(), 16., 16., scale)
                .unwrap();
            let pixels = software(&frame);
            let x = (2. * scale) as usize;
            let y = (8. * scale) as usize;
            let at = (y * side + x) * 4;
            assert_eq!(pixels[at..at + 3], if right { [255; 3] } else { [0, 0, 255] });
            assert_eq!(frame.pages.len(), 1);
            #[cfg(target_os = "macos")]
            if let Some(renderer) = &metal {
                let source = inuit_gpu::Source {
                    records: frame.records,
                    masks: &frame.pages,
                    pictures: &frame.images,
                    marks: &frame.marks,
                };
                let gpu = renderer.render(&source, side as u32, side as u32).unwrap();
                for (a, b) in pixels.chunks_exact(4).zip(gpu.pixels.chunks_exact(4)) {
                    assert_eq!(a[..3], b[..3]);
                }
            }
        }
    }
}

#[test]
fn invalid_sources_fail_before_visibility_or_asset_lookup() {
    let mut host = host();
    let ir = lower_for_inuit("image href={icon}").unwrap();
    for bad in [
        "path:v2:M 0 0",
        "path:v1:",
        "path:v1:M 3",
        "path:v1:L 1 2",
        "path:v1:M 2049 0",
        "path:v1:M 0 0 Z Z",
    ] {
        let data = format!(r#"{{"icon":"{bad}"}}"#);
        assert!(
            host.frame(ir.as_bytes(), data.as_bytes(), 16., 16., 2.)
                .is_err(),
            "{bad}"
        );
    }
}
