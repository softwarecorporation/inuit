//! Each graphics processor draws the same records as the processor.
#![cfg(any(target_os = "macos", feature = "vulkan"))]

/// A file of the `examples` folder, wherever the workspace was built.
fn example(path: &str) -> String {
    let mut file = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    file.push("../..");
    file.push(path);
    file.to_str()
        .expect("the workspace path is text")
        .to_string()
}

use inuit_gpu::{Source, TOLERANCE};

/// The largest difference, and how many pixels differ by more than `limit`.
fn compare(gpu: &[u8], processor: &[u8], limit: u8) -> (u8, usize) {
    assert_eq!(gpu.len(), processor.len());
    let (mut largest, mut beyond) = (0u8, 0usize);
    for (one, other) in gpu.chunks_exact(4).zip(processor.chunks_exact(4)) {
        let mut worst = 0u8;
        for channel in 0..3 {
            worst = worst.max(one[channel].abs_diff(other[channel]));
        }
        largest = largest.max(worst);
        if worst > limit {
            beyond += 1;
        }
    }
    (largest, beyond)
}

fn host() -> inuit::Host {
    let (font, index) = match std::env::var_os("INUIT_TEST_FONT") {
        Some(path) => (std::fs::read(path).unwrap(), 0),
        None => inuit::system_font().unwrap_or_else(|_| {
            (include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0)
        }),
    };
    inuit::Host::new(font, index).unwrap()
}

// Avoid initializing Metal and MoltenVK concurrently in the same process.
static DEVICE: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(target_os = "macos")]
#[test]
fn metal_parity() {
    let _guard = DEVICE.lock().unwrap();
    if objc2_metal::MTLCreateSystemDefaultDevice().is_none() {
        eprintln!("Skipping Metal parity: no Metal device");
        return;
    }
    let renderer = inuit_gpu::metal::Renderer::new().unwrap();
    screens(|source, w, h| renderer.render(source, w, h).unwrap());
}

#[cfg(target_os = "macos")]
#[test]
fn the_wave_keeps_its_colour_between_two_red_letters() {
    use inuit_scene::op;

    let _guard = DEVICE.lock().unwrap();
    let geist = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = inuit::Host::new(geist.to_vec(), 0).unwrap();
    for (data, index) in inuit::system_fallbacks() {
        host.add_fallback(data, index).unwrap();
    }
    // A repeated glyph shares its page after the screen's own picture.
    // The next frame uses the same atlas entry but has no other pictures.
    let pair = inuit_crepus::lower_for_inuit(
        "vstack\n  img w-4 h-4 src=\"{dot}\"\n  span text-[32px] \"🌊🌊\"\n",
    ).unwrap();
    let context = include_bytes!("../../../examples/scene/context.json");
    let mixed = host.frame(pair.as_bytes(), context, 120., 68., 1.).unwrap();
    assert_eq!(mixed.images.len(), 2);
    let pages: Vec<_> = mixed.records.iter().filter(|r| r.op == op::IMAGE).map(|r| r.extra).collect();
    assert_eq!(pages, [0, 1, 1]);

    let screen = include_str!("../../../examples/emoji/Wave.inui");
    let ir = inuit_crepus::lower_for_inuit(screen).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 120., 68., 1.).unwrap();
    assert_eq!(frame.records.iter().map(|r| r.op).collect::<Vec<_>>(),
        [op::RECT, op::BLIT, op::IMAGE, op::BLIT]);
    let pixels = inuit::software(&frame);
    let expected = include_bytes!("../../../examples/emoji/Wave.png");
    assert!(inuit::png_bytes(120, 68, &pixels) == expected, "the wave or its neighbours changed");

    if objc2_metal::MTLCreateSystemDefaultDevice().is_none() {
        eprintln!("Skipping wave parity: no Metal device");
        return;
    }
    let source = Source {
        records: frame.records,
        masks: &frame.pages,
        pictures: &frame.images,
        marks: &frame.marks,
    };
    let renderer = inuit_gpu::metal::Renderer::new().unwrap();
    let gpu = renderer.render(&source, 120, 68).unwrap();
    let (largest, beyond) = compare(&gpu.pixels, &pixels, TOLERANCE);
    eprintln!("Wave: largest RGB difference {largest}, {beyond} pixels beyond tolerance");
    assert_eq!(beyond, 0);
}

#[cfg(feature = "vulkan")]
fn vulkan_renderer() -> Option<inuit_gpu::vulkan::Renderer> {
    match inuit_gpu::vulkan::Renderer::new() {
        Ok(renderer) => Some(renderer),
        Err(error) if error.starts_with("Vulkan loader unavailable:")
            || error == "Vulkan: ERROR_INCOMPATIBLE_DRIVER"
            || error == "no Vulkan compute queue" => {
            eprintln!("Skipping Vulkan parity: {error}");
            None
        }
        Err(error) => panic!("Vulkan initialization failed: {error}"),
    }
}

#[cfg(feature = "vulkan")]
#[test]
fn vulkan_parity() {
    let _guard = DEVICE.lock().unwrap();
    let Some(mut renderer) = vulkan_renderer() else { return };
    screens(|source, w, h| renderer.render(source, w, h).unwrap());
}

#[cfg(feature = "vulkan")]
#[test]
fn vulkan_blends_clipped_pages_over_a_border() {
    use inuit_scene::{DrawRecord, op};
    use inuit_text::{MaskPage, RgbaPage};

    let _guard = DEVICE.lock().unwrap();
    let rect = DrawRecord {
        op: op::RECT,
        color: 0xff3311af,
        rect: [0., 0., 11., 7.],
        clip: [0., 0., 11., 7.],
        detail: [0., 1., 2., 3.],
        extra: 0x1122ffff,
        border: 1.25,
    };
    let image = DrawRecord {
        op: op::IMAGE,
        rect: [1., 1., 9., 5.],
        detail: [0., 0., 2., 1.],
        extra: 0,
        ..rect
    };
    let mask = DrawRecord {
        op: op::BLIT,
        rect: [3., 3., 5., 1.],
        clip: [4., 3., 4., 1.],
        detail: [0., 0., 5., 1.],
        extra: 0,
        ..rect
    };
    let source = Source {
        records: &[rect, image, mask],
        masks: &[MaskPage {
            width: 5,
            height: 1,
            pixels: &[255, 120, 0, 211, 255],
        }],
        marks: &[],
        pictures: &[RgbaPage {
            width: 2,
            height: 1,
            pixels: &[1, 100, 200, 255, 0, 250, 127, 119],
        }],
    };
    let mut expected = [0; 11 * 7 * 4];
    inuit_soft::paint(
        source.records,
        source.masks,
        source.pictures,
        &mut inuit_soft::Target {
            width: 11,
            height: 7,
            stride: 44,
            pixels: &mut expected,
        },
    );
    let Some(mut renderer) = vulkan_renderer() else { return };
    let picture = renderer.render(&source, 11, 7).unwrap();
    assert_eq!(compare(&picture.pixels, &expected, TOLERANCE).1, 0);
}

fn screens(mut render: impl FnMut(&Source<'_>, u32, u32) -> inuit_gpu::Picture) {
    narrow_blur(&mut render);
    let mut check = |frame: &inuit::Frame<'_>, w, h| {
        assert!(!frame.records.is_empty());
        let source = Source {
            records: frame.records,
            masks: &frame.pages,
            pictures: &frame.images,
            marks: &frame.marks,
        };
        let gpu = render(&source, w, h);
        let (largest, beyond) = compare(&gpu.pixels, &inuit::software(frame), TOLERANCE);
        eprintln!("{w}x{h}: largest RGB difference {largest}, {beyond} pixels beyond tolerance");
        assert_eq!(beyond, 0);
    };
    let mut host = host();
    host.set_folder(example("examples/effects"));
    let group = include_bytes!("../../../examples/effects/group.v7.json");
    let frame = host.frame(group, b"{}", 160., 140., 1.).unwrap();
    assert_eq!(frame.records.iter().filter(|r| r.operation() == inuit_scene::op::BEGIN).count(), 2);
    check(&frame, 160, 140);
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/effects/Groups.inui")).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 320., 320., 1.).unwrap();
    assert!(frame.records.iter().any(|r| r.operation() == inuit_scene::op::BEGIN && r.border == 0.5));
    check(&frame, 320, 320);
    let blur = include_str!("../../../examples/effects/blur.v7.json");
    for size in ["blur-sm", "blur-3xl"] {
        let ir = blur.replace("blur-sm", size);
        let frame = host.frame(ir.as_bytes(), b"{}", 160., 140., 1.).unwrap();
        assert!(frame.records.iter().any(|r| r.operation() == inuit_scene::op::BEGIN && r.extra != 0));
        check(&frame, 160, 140);
    }
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/effects/Blur.inui")).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 320., 320., 2.).unwrap();
    assert!(frame.records.iter().any(|r| r.operation() == inuit_scene::op::BEGIN && r.extra == 24));
    check(&frame, 640, 640);
    let rounded = include_bytes!("../../../examples/effects/rounded.v7.json");
    for context in [b"{}".as_slice(), include_bytes!("../../../examples/effects/scrolled.json")] {
        let frame = host.frame(rounded, context, 160., 140., 1.).unwrap();
        assert!(frame.records.iter().any(|r| r.clip_index() == 2));
        check(&frame, 160, 140);
    }
    let clipped = include_str!("../../../examples/effects/clipped.v7.json");
    for (ir, w, h) in [
        (clipped.to_owned(), 160, 140),
        // A retained frame first changes only the table, then only geometry.
        (clipped.replace("#302080", "#fff080"), 160, 140),
        (clipped.replace("#302080", "#fff080").replace("\"cornerRadius\":20", "\"cornerRadius\":4"), 160, 140),
        (inuit_crepus::lower_for_inuit(include_str!("../../../examples/effects/Gradient.inui")).unwrap(), 320, 544),
    ] {
        let frame = host.frame(ir.as_bytes(), b"{}", w as f32, h as f32, 1.).unwrap();
        let effects = inuit_scene::split_effects(frame.records).1;
        if w == 320 {
            assert_eq!(effects.len(), 5);
            assert!(frame.records.iter().any(|r| r.operation() == inuit_scene::op::IMAGE && r.clip_index() == 1
                && r.rect[2] > r.clip[2] && r.rect[3] > r.clip[3]));
            let shadow = inuit_scene::DrawRecord::shadow([0., 6.], 15., 0x16244299);
            assert!(effects.iter().any(|r| r.effect() == shadow.effect()));
            assert!(effects.iter().any(|r| r.color == inuit_scene::RADIAL_GRADIENT));
        } else {
            assert_eq!(effects.iter().map(|r| r.color).collect::<Vec<_>>(), [1, 2, 3]);
        }
        check(&frame, w, h);
    }
    let frame = host.frame(clipped.as_bytes(), b"{}", 160., 140., 2.).unwrap();
    let effects = inuit_scene::split_effects(frame.records).1;
    assert_eq!(effects[1].rect, [-7., 10., 18., 0.]);
    assert_eq!(effects[2].rect, [96., 40., 40., 0.]);
    check(&frame, 320, 280);
    let ir = std::fs::read_to_string(example("examples/keycap/keycap.v7.json")).unwrap();
    for context in [
        example("examples/keycap/selected.json"),
        example("examples/keycap/idle.json"),
    ] {
        let context = std::fs::read_to_string(context).unwrap();
        let context = context.as_str();
        let frame = host
            .frame(ir.as_bytes(), context.as_bytes(), 64.0, 24.0, 2.0)
            .unwrap();
        check(&frame, 128, 48);
    }
    // A box with a border, cut off by a clip, with text and a picture: the
    // fixture under examples/scene. Its fill lies inside its border.
    let bordered = std::fs::read_to_string(example("examples/scene/scene.v7.json")).unwrap();
    let context = std::fs::read_to_string(example("examples/scene/context.json")).unwrap();
    let context = context.as_str();
    let frame = host.frame(bordered.as_bytes(), context.as_bytes(), 160.0, 140.0, 1.0).unwrap();
    check(&frame, 160, 140);
    host.set_folder(example("examples/companion"));
    let screen =
        std::fs::read_to_string(example("examples/companion/CompanionScreen.inui")).unwrap();
    let ir = inuit_crepus::lower_for_inuit(&screen).unwrap();
    let context = std::fs::read_to_string(example("examples/companion/context.json")).unwrap();
    let context = context.as_str();
    let frame = host
        .frame(ir.as_bytes(), context.as_bytes(), 390.0, 844.0, 2.0)
        .unwrap();
    check(&frame, 780, 1688);
    // A placeholder is text at half the transparency of its colour. Its ink
    // must cover what is under it once, on a graphics processor as on the
    // processor.
    let placeholder = br#"{"version":7,"root":[{"kind":"input","bind":"query","placeholder":"Search"}]}"#;
    let frame = host.frame(placeholder, br#"{"query":""}"#, 200.0, 40.0, 2.0).unwrap();
    check(&frame, 400, 80);
}

fn narrow_blur(render: &mut impl FnMut(&Source<'_>, u32, u32) -> inuit_gpu::Picture) {
    use inuit_scene::{DrawRecord, op};
    let viewport = [0., 0., 4., 9.];
    let screen = [0., 0., 9., 9.];
    let records = [
        DrawRecord { op: op::BEGIN, extra: 1, border: 1., ..DrawRecord::fill(viewport, screen, 1) },
        DrawRecord::fill([3., 0., 1., 9.], screen, 0xff00_00ff),
        DrawRecord::end(),
    ];
    let source = Source { records: &records, masks: &[], pictures: &[], marks: &[] };
    let gpu = render(&source, 9, 9);
    let mut expected = [0; 9 * 9 * 4];
    let mut scratch = vec![0; inuit_soft::scratch_bytes(&records)];
    inuit_soft::paint_with_scratch(&records, &(source.masks, source.pictures),
        &mut inuit_soft::Target { pixels: &mut expected, stride: 36, width: 9, height: 9 }, &mut scratch).unwrap();
    // The last column gets 85, then 57, then 38 when every pass stops at x=4.
    let red = (4 * 9 + 3) * 4 + 2;
    assert_eq!(expected[red], 38);
    assert_eq!(gpu.pixels[red], 38);
    assert_eq!(compare(&gpu.pixels, &expected, TOLERANCE).1, 0);
}
