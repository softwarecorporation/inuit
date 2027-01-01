use inuit::{FrameError, Host};

#[test]
fn raw_text_has_the_same_tree_inline_in_a_file_and_in_a_section() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/crepus");
    let mut host = Host::new(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    for width in [639., 640.] {
        let mut draw = |file: &str| {
            let ir = inuit_crepus::lower_for_inuit_at(&dir.join(file)).unwrap();
            let frame = host.frame(ir.as_bytes(), b"{}", width, 40., 1.).unwrap();
            (inuit::tree_json(&frame), inuit::software(&frame))
        };
        let inline = draw("raw.crepus");
        for file in ["include.inui", "include-prop.inui", "section.inui"] {
            let included = draw(file);
            assert_eq!(included.0, inline.0, "{file} at {width}");
            assert!(included.1 == inline.1, "{file} at {width}");
        }
    }
}

#[test]
fn adaptive_raw_text_keeps_one_body_and_the_selected_axis() {
    use inuit_core::{Kind, tree::Axis};
    let mut host = Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit("span sm:flex-row dark:bg-[#112233]\n  {\"one body\"}\n").unwrap();
    assert_eq!(ir.matches("one body").count(), 1);
    for scale in [1., 2.] {
        for (width, data, axis) in [
            (639., r#"{"inuit":{"appearance":"dark"}}"#, Axis::Column),
            (640., "{}", Axis::Row),
        ] {
            let frame = host.frame(ir.as_bytes(), data.as_bytes(), width, 40., scale).unwrap();
            let nodes = frame.screen.nodes;
            assert_eq!(nodes.len(), 3);
            assert_eq!((nodes[1].kind, nodes[1].axis), (Kind::Stack, axis));
            assert_eq!(nodes[2].text, "one body");
            if width < 640. {
                assert_eq!(nodes[1].style.background, Some(0x112233ff));
            }
        }
        for attr in ["for", "htmlFor", ":for", ":htmlFor"] {
            let source = format!("label {attr}=\"name\" sm:flex-row\n  {{\"Name\"}}\ninput #name bind=name\n");
            let ir = inuit_crepus::lower_for_inuit(&source).unwrap();
            let frame = host.frame(ir.as_bytes(), b"{}", 640., 80., scale).unwrap();
            let nodes = frame.screen.nodes;
            assert_eq!(nodes[1].axis, Axis::Row);
            let target = nodes[1].semantics.unwrap().label_for;
            assert_eq!(nodes[target as usize].key, "name");
        }
    }
}

#[test]
fn adaptive_widths_are_inclusive_and_appearance_overrides_width() {
    let mut host = Host::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit(concat!(
        "div items-start sm:flex-row md:gap-2\n",
        "  div h-[8px] 2xl:w-[60px] xl:w-[50px] lg:w-[40px] md:w-[30px] sm:w-[20px] w-[10px] ",
        "dark:md:bg-[#334455] sm:dark:bg-[#223344] dark:bg-[#112233] sm:bg-[#abcdef] bg-[#ffffff]\n",
        "  div h-[8px] w-[6px]\n",
    )).unwrap();
    for (i, min) in [640., 768., 1024., 1280., 1536.].into_iter().enumerate() {
        for (width, tier) in [(min - 0.25, i), (min, i + 1)] {
            for dark in [false, true] {
                let data = if dark { r#"{"inuit":{"appearance":"dark"}}"# } else { r#"{"theme":{"name":"Sample Dark"}}"# };
                let frame = host.frame(ir.as_bytes(), data.as_bytes(), width, 40., 2.).unwrap();
                let w = (tier + 1) as f32 * 20.;
                assert_eq!(frame.layout.nodes[2].rect.w, w, "width {width}");
                let next = frame.layout.nodes[3].rect;
                assert_eq!((next.x, next.y), match tier { 0 => (0., 16.), 1 => (w, 0.), _ => (w + 16., 0.) });
                let fill = match (dark, tier) {
                    (false, 0) => 0xffffffff, (false, _) => 0xabcdefff,
                    (true, 0) => 0x112233ff, (true, 1) => 0x223344ff, _ => 0x334455ff,
                };
                assert_eq!(frame.screen.nodes[2].style.background, Some(fill));
            }
        }
    }
}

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
