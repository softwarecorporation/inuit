use inuit::{Host, software};
use inuit_crepus::{OfflineSurface, lower_for_inuit, lower_snapshot_with_surfaces};

#[test]
fn svg_tints_reuse_the_composited_alpha_under_a_clip() {
    use inuit_scene::DrawRecord;
    use inuit_soft::{Target, repaint};
    use inuit_text::RgbaPage;

    let svg = br##"<svg width="9" height="7" color="#ff0000"><g opacity="0.5">
        <rect width="6" height="7" fill="currentColor"/>
        <rect x="3" width="5" height="7" fill="#0000ff"/></g></svg>"##;
    for scale in [1., 2.] {
        let mask = inuit::SvgMask::decode(svg, scale, |_| unreachable!()).unwrap();
        let page = mask.page();
        assert_eq!((page.width, page.height), (9 * scale as u32, 7 * scale as u32));
        let rgba = inuit_image::decode_svg(svg, scale, |_| unreachable!()).unwrap();
        assert_eq!(&rgba.pixels[..4], &[255, 0, 0, 128]);
        let overlap = 4 * (4. * scale) as usize;
        assert_eq!(&rgba.pixels[overlap..overlap + 4], &[0, 0, 255, 128]);
        assert!(page.pixels.iter().copied().eq(rgba.pixels.chunks_exact(4).map(|p| p[3])));
        let screen = [0., 0., 24., 20.];
        let pages: (&[_], &[RgbaPage]) = (&[page], &[]);
        let mut target = Target { width: 24, height: 20, stride: 96, pixels: &mut [0; 24 * 20 * 4] };
        let mut old = None::<[DrawRecord; 2]>;
        for (color, bgra) in [
            (0xff0000ff, [0, 0, 128, 255]),
            (0x00ff0080, [0, 64, 0, 255]),
            (0x0000ff00, [0, 0, 0, 255]),
        ] {
            let scene = [
                DrawRecord::fill(screen, screen, 0x000000ff),
                mask.blit(0, [2, 3], [4., 4., 12., 10.], color),
            ];
            repaint(old.as_ref().map(|s| s.as_slice()), &scene, &pages, &mut target);
            let at = |x: usize| &target.pixels[(5 * 24 + x) * 4..][..4];
            assert_eq!(at(3), &[0, 0, 0, 255]);
            assert_eq!(at(6), &bgra);
            old = Some(scene);
        }
    }
}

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
fn offline_surfaces_keep_the_full_image_but_clip_paint_and_hits() {
    let rgba = [236, 35, 19, 255].repeat(12 * 8);
    let surfaces = [OfflineSurface {
        src: "card.html",
        width: 12,
        height: 8,
        rgba: &rgba,
    }];
    for source in [
        "vstack p-[2px]\n  vstack w-[8px] h-[6px] overflow-hidden\n    embed card.html adapter=\"webview\"",
        r#"<vstack class="p-[2px]"><vstack class="w-[8px] h-[6px] overflow-hidden"><island src="card.html" adapter="webview"/></vstack></vstack>"#,
    ] {
        let (ir, data) =
            lower_snapshot_with_surfaces(source, &serde_json::json!({}), &surfaces).unwrap();
        let mut host = host();
        for scale in [1., 1.5, 2.] {
            let frame = host
                .frame(ir.as_bytes(), data.as_bytes(), 18., 14., scale)
                .unwrap();
            assert!(frame.warnings().is_empty());
            let image = frame
                .screen
                .nodes
                .iter()
                .position(|n| n.kind == inuit_core::Kind::Image)
                .unwrap();
            let rect = frame.layout.nodes[image].rect;
            assert_eq!(
                [rect.x, rect.y, rect.w, rect.h],
                [2., 2., 12., 8.].map(|n| n * scale)
            );
            let pixels = software(&frame);
            let width = frame.layout.width as usize;
            for (i, pixel) in pixels.chunks_exact(4).enumerate() {
                let (x, y) = ((i % width) as f32 + 0.5, (i / width) as f32 + 0.5);
                let visible =
                    (2. * scale..10. * scale).contains(&x) && (2. * scale..8. * scale).contains(&y);
                assert_eq!(pixel[..3] == [19, 35, 236], visible, "{x},{y} at {scale}x");
                assert_eq!(frame.hit(x, y) == Some(image as u32), visible);
            }
            assert_eq!(
                inuit::tap_line(&frame, 3. * scale, 3. * scale, serde_json::Value::Null)["hit"],
                false
            );
            assert_eq!(
                inuit::tree_json(&frame)["accessibility"],
                serde_json::json!([])
            );
        }
    }
}

#[test]
fn retained_picture_tracks_dimensions_at_fixed_bounds() {
    let source = "image href={photo} w-[24px] h-[24px] object-cover";
    let wide = br#"{"photo":{"width":2,"height":1,"rgba":[255,0,0,255,0,0,255,255]}}"#;
    let tall = br#"{"photo":{"width":1,"height":2,"rgba":[255,0,0,255,0,0,255,255]}}"#;
    let mut live = inuit::ScreenFrames::new(host(), source, wide).unwrap();
    let ir = lower_for_inuit(source).unwrap();
    for scale in [1., 1.5, 2., 1.] {
        let mut previous = None;
        for data in [wide, tall, wide] {
            live.handle().set_data(data).unwrap();
            let expected = software(&host().frame(ir.as_bytes(), data, 24., 24., scale).unwrap());
            assert!(previous.as_ref() != Some(&expected));
            live.show(&[], 24., 24., scale, &mut |frame| {
                assert!(software(frame) == expected, "scale {scale}");
            }).unwrap();
            previous = Some(expected);
        }
    }
}

#[test]
fn retained_files_can_repeat_and_change_order() {
    let source = "hstack\n  image href={a} w-6 h-6\n  image href={b} w-6 h-6\n  image href={a} w-6 h-6";
    let first = br#"{"a":"noon.svg","b":"sixteen.png"}"#;
    let swapped = br#"{"a":"sixteen.png","b":"noon.svg"}"#;
    let added = br#"{"a":"adam7.png","b":"sixteen.png"}"#;
    let mut live = inuit::ScreenFrames::new(host(), source, first).unwrap();
    let ir = lower_for_inuit(source).unwrap();
    for scale in [1., 2., 1.] {
        for (data, pages) in [
            (first.as_slice(), [0, 1, 0]),
            (swapped, [1, 0, 1]),
            (added, [2, 1, 2]),
            (first, [0, 1, 0]),
        ] {
            live.handle().set_data(data).unwrap();
            let expected = software(&host().frame(ir.as_bytes(), data, 72., 24., scale).unwrap());
            live.show(&[], 72., 24., scale, &mut |frame| {
                let actual = frame.records.iter()
                    .filter(|r| r.operation() == inuit_scene::op::IMAGE)
                    .map(|r| r.extra).collect::<Vec<_>>();
                assert_eq!(actual, pages);
                assert!(software(frame) == expected);
            }).unwrap();
        }
    }
}

#[test]
fn retained_files_follow_compaction_even_when_clipped() {
    let root = std::env::temp_dir().join(format!("inuit-pages-{}", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let write = |name: &str, color: &str| {
        std::fs::write(root.join(name), format!(r#"<svg width="768" height="768"><rect width="768" height="768" fill="{color}"/></svg>"#)).unwrap();
    };
    write("a.svg", "red");
    write("b.svg", "blue");
    write("c.svg", "green");
    let mut h = host();
    h.set_folder(&root);
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"row","children":[
        {"kind":"image","srcBind":"a","style":{"width":8,"height":8,"flexShrink":0}},
        {"kind":"image","srcBind":"b","style":{"width":8,"height":8,"marginLeft":4,"flexShrink":0}}
    ]}]}"#;
    let ab = br#"{"a":"a.svg","b":"b.svg"}"#;
    let cb = br#"{"a":"c.svg","b":"b.svg"}"#;
    let mut live = inuit::ScreenFrames::from_ir(h, ir.to_vec(), ab).unwrap();
    let mut draw = |data: &[u8], width, pages: &[u32]| {
        live.handle().set_data(data).unwrap();
        let mut pixels = Vec::new();
        live.show(&[], width, 8., 1., &mut |frame| {
            let actual: Vec<_> = frame.records.iter().filter(|r| r.operation() == inuit_scene::op::IMAGE).map(|r| r.extra).collect();
            assert_eq!(actual, pages);
            assert_eq!(frame.images.len(), 2);
            pixels = software(frame);
        }).unwrap();
        pixels
    };
    let first = draw(ab, 20., &[0, 1]);
    assert_eq!(&first[48..52], &[255, 0, 0, 255]);
    draw(ab, 8., &[0]);
    write("b.svg", "red");
    draw(cb, 8., &[1]);
    draw(cb, 8., &[1]);
    let changed = draw(cb, 20., &[1, 0]);
    assert_ne!(first[..4], changed[..4]);
    assert_eq!(first[48..52], changed[48..52]);
    assert!(changed == draw(cb, 20., &[1, 0]));
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn failed_measurement_keeps_only_previously_cached_files() {
    let mut host = Host::with_room(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0, 65536).unwrap();
    host.set_folder(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/pictures"));
    let ir = br#"{"version":7,"root":[{"kind":"image","srcBind":"photo"},{"kind":"text","bind":"label"}]}"#;
    let first = br#"{"photo":"noon-1.png","label":""}"#;
    let original = software(&host.frame(ir, first, 128., 64., 1.).unwrap());
    for name in ["adam7.png", "sixteen.png"] {
        let data = serde_json::json!({"photo":name, "label":"hello ".repeat(600)}).to_string();
        assert!(matches!(host.frame(ir, data.as_bytes(), 128., 64., 1.), Err(inuit::FrameError::Full(_))));
    }
    // Inspect the cache before drawing the original name could reload it.
    let empty = host.frame(br#"{"version":7,"root":[]}"#, b"{}", 128., 64., 1.).unwrap();
    assert_eq!(empty.images.len(), 1);
    assert!(software(&host.frame(ir, first, 128., 64., 1.).unwrap()) == original);
}

#[test]
fn changing_folder_reloads_the_same_relative_picture() {
    let ir = lower_for_inuit("image href=\"noon.svg\" w-[24px] h-[24px]").unwrap();
    let mut live = host();
    let draw = |host: &mut Host| {
        let frame = host.frame(ir.as_bytes(), b"{}", 24., 24., 1.5).unwrap();
        let page = &frame.images[0];
        ((page.width, page.height), software(&frame))
    };
    let original = draw(&mut live);
    let folder = std::env::temp_dir().join(format!("inuit-picture-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let file = folder.join("noon.svg");
    std::fs::write(&file, r#"<svg width="16" height="8"><rect width="16" height="8" fill="red"/></svg>"#).unwrap();
    live.set_folder(&folder);
    let mut fresh = host();
    fresh.set_folder(&folder);
    let expected = draw(&mut fresh);
    let actual = draw(&mut live);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(folder).unwrap();
    assert_ne!(original.0, expected.0);
    assert!(original.1 != expected.1);
    assert_eq!(actual.0, expected.0);
    assert!(actual.1 == expected.1);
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
fn retained_paths_share_coverage_but_keep_their_own_ink_and_position() {
    let source = "hstack
  image href={a} w-6 h-6 text-[#ff0000]
  image href={b} w-6 h-6
  image href={a} w-6 h-6 text-[#0000ff]
  image href={a} w-6 h-6 [stroke-width:2px]
  image href={a} w-6 h-6 [stroke-width:4px]
  image href={a} w-6 h-5 [stroke-width:4px]";
    let first = br#"{"a":"path:v1:M 0 0 L 20 0 L 0 20 Z","b":"path:v1:M 0 0 L 20 0 L 20 20 Z"}"#;
    let changed = br#"{"a":"path:v1:M 0 0 L 20 0 L 20 20 Z","b":"path:v1:M 0 0 L 20 0 L 20 20 Z"}"#;
    let mut live = inuit::ScreenFrames::new(host(), source, first).unwrap();
    for data in [first.as_slice(), changed.as_slice(), first.as_slice()] {
        live.handle().set_data(data).unwrap();
        live.show(&[], 144., 24., 1., &mut |frame| {
            let pages: Vec<_> = frame.records.iter().filter(|r| r.operation() == inuit_scene::op::BLIT)
                .map(|r| r.extra).collect();
            assert_eq!(pages, if data == first { [0, 1, 0, 2, 3, 4] } else { [0, 0, 0, 1, 2, 3] });
            let pixels = software(frame);
            let at = |x: usize| &pixels[(8 * 144 + x) * 4..(8 * 144 + x + 1) * 4];
            assert_eq!(at(2), if data == first { [0, 0, 255, 255] } else { [255; 4] });
            assert_eq!(at(50), if data == first { [255, 0, 0, 255] } else { [255; 4] });
        }).unwrap();
    }
}

#[test]
fn path_classes_select_fill_or_scaled_round_stroke() {
    let mut host = host();
    let data = br#"{"icon":"path:v1:M 2 2 L 18 2 L 18 18 L 2 18 Z M 7 7 L 13 7 L 13 13 L 7 13 Z"}"#;
    for scale in [1., 1.5, 2.] {
        for (class, expected) in [
            ("", [true, true, true]),
            ("[fill-rule:evenodd]", [true, true, false]),
            ("[stroke-width:4px]", [true, false, false]),
            ("[fill-rule:evenodd] [fill-rule:nonzero]", [true, true, true]),
        ] {
            let source = format!("image href={{icon}} w-5 h-5 text-[#ff0000] {class}");
            let ir = lower_for_inuit(&source).unwrap();
            let frame = host.frame(ir.as_bytes(), data, 20., 20., scale).unwrap();
            let pixels = software(&frame);
            let side = (20. * scale) as usize;
            let row = (10. * scale) as usize * side;
            let ink = |x: usize| pixels[(row + x) * 4] == 0;
            assert_eq!([2., 4., 10.].map(|x| ink((x * scale) as usize)), expected, "{class} at {scale}");
            if class.starts_with("[stroke-width:") {
                assert_eq!((0..side / 4).filter(|&x| ink(x)).count(), (4. * scale) as usize);
            }
        }
    }
}

#[test]
fn open_curve_has_round_caps_and_no_closing_edge() {
    let mut host = host();
    let ir = lower_for_inuit(r##"<image href="path:v1:M 4 14 Q 10 2 16 14" class="w-5 h-5 text-[#ff0000] [stroke-width:4px]" />"##).unwrap();
    for scale in [1., 1.5, 2.] {
        let frame = host.frame(ir.as_bytes(), b"{}", 20., 20., scale).unwrap();
        let pixels = software(&frame);
        let side = (20. * scale) as usize;
        let at = |x: f32, y: f32| pixels[((y * scale) as usize * side + (x * scale) as usize) * 4];
        assert_eq!(at(10., 8.), 0); // Quadratic midpoint.
        assert_eq!(at(10., 14.), 255);
        assert_eq!(at(3., 14.), 0);
        assert_eq!(at(1., 14.), 255);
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
