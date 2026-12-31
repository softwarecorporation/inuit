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

// The GLES harness runs inside the library to exercise its private packer.
#[cfg(inuit_gles_test)]
use crate as inuit_gpu;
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
#[cfg(not(inuit_gles_test))]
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
    mask_destinations(&renderer);
    screens(|source, w, h| {
        let picture = renderer.render(source, w, h).unwrap();
        if inuit_scene::split_effects(source.records).1.is_empty() {
            // An unreferenced clip selects the general shader without changing the picture.
            let mut records = source.records.to_vec();
            records.push(inuit_scene::DrawRecord::rounded_clip([0.; 4], [0.; 4], 0));
            let general = renderer.render(&Source { records: &records, ..*source }, w, h).unwrap();
            assert!(picture.pixels == general.pixels, "plain and general Metal shaders differ at {w} × {h}");
        }
        picture
    });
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

#[cfg(all(feature = "vulkan", not(inuit_gles_test)))]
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

#[cfg(all(feature = "vulkan", not(inuit_gles_test)))]
#[test]
fn vulkan_parity() {
    let _guard = DEVICE.lock().unwrap();
    let Some(mut renderer) = vulkan_renderer() else { return };
    screens(|source, w, h| renderer.render(source, w, h).unwrap());
}

#[cfg(all(feature = "gles", target_os = "linux", target_arch = "x86_64"))]
#[test]
#[ignore = "run with scripts/inuit-gles-test.sh"]
fn desktop_gles() {
    use inuit_gpu::Renderer;
    use inuit_scene::DrawRecord;
    assert!(cfg!(inuit_gles), "desktop GLES was requested but not built");
    assert!(Renderer::new().is_err(), "the test must run without Vulkan");
    if std::env::var_os("INUIT_GLES").is_none() {
        assert!(Renderer::for_desktop().is_none());
        return;
    }
    let mut renderer = Renderer::for_desktop().unwrap();
    let rect = [0., 0., 17., 13.];
    let records = [DrawRecord::fill(rect, rect, 0x284060ff)];
    let source = Source { records: &records, masks: &[], pictures: &[], marks: &[] };
    assert!(renderer.render(&source, 4096, 4096).is_err());
    assert!(renderer.render(&source, 524281, 1).is_err());
    let first = renderer.render(&source, 17, 13);
    if std::env::var("MESA_GLES_VERSION_OVERRIDE").unwrap() == "3.0" {
        assert_eq!(first.err().unwrap(), "GLES dispatch failed: 0x3009");
        return;
    }
    let expected = [0x60, 0x40, 0x28, 255].repeat(17 * 13);
    assert_eq!(first.unwrap().pixels, expected);
    // The packed prefix, not a page's address or mark, decides reuse.
    let blit = DrawRecord {
        op: inuit_scene::op::BLIT, color: 0xffffffff, rect: [0., 0., 1., 1.],
        detail: [0., 0., 1., 1.], ..records[0]
    };
    let mut mask = [0u8];
    for coverage in [0, 0, 255, 255, 0] {
        mask[0] = coverage;
        let masks = [inuit_text::MaskPage { width: 1, height: 1, pixels: &mask }];
        let changed = Source { records: &[records[0], blit], masks: &masks, marks: &[1], pictures: &[] };
        let mut got = renderer.render(&changed, 17, 13).unwrap().pixels;
        assert_eq!(&got[..4], if coverage == 0 { &expected[..4] } else { &[255; 4] });
        assert_eq!(got[4..], expected[4..]);
        got.fill(0);
    }
    let mut second = Renderer::for_desktop().unwrap();
    assert!(second.render(&source, 17, 13).is_err());
    drop(second);
    std::thread::scope(|scope| scope.spawn(move || {
        screens(|source, w, h| renderer.render(source, w, h).unwrap());
    }).join().unwrap());
    assert_eq!(Renderer::for_desktop().unwrap().render(&source, 17, 13).unwrap().pixels, expected);
}

#[cfg(all(feature = "vulkan", not(inuit_gles_test)))]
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
        extra: 1,
        ..rect
    };
    let mask = DrawRecord {
        op: op::BLIT,
        rect: [3., 3., 5., 1.],
        clip: [4., 3., 4., 1.],
        detail: [1., 0., 5., 1.],
        extra: 2,
        ..rect
    };
    let idle = MaskPage { width: 1, height: 1, pixels: &[0] };
    let unused = RgbaPage { width: 1, height: 1, pixels: &[0; 4] };
    let source = Source {
        records: &[rect, image, mask],
        masks: &[idle, idle, MaskPage {
            width: 6,
            height: 1,
            pixels: &[0, 255, 120, 0, 211, 255],
        }, idle],
        marks: &[],
        pictures: &[unused, RgbaPage {
            width: 2,
            height: 1,
            pixels: &[1, 100, 200, 255, 0, 250, 127, 119],
        }, unused],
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

pub(crate) fn screens(mut render: impl FnMut(&Source<'_>, u32, u32) -> inuit_gpu::Picture) {
    mesh_edges(&mut render);
    translucent_effects(&mut render);
    narrow_blur(&mut render);
    turned_edges(&mut render);
    turned_picture(&mut render);
    let mut host = host();
    // The left column has coverage even though its centre misses the picture.
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"start","children":[
        {"kind":"stack","axis":"column","style":{"width":0.875,"height":8}},
        {"kind":"image","srcBind":"photo","style":{"width":15.125,"height":8,"objectFit":"fill"}}]}]}"#;
    let data = br#"{"photo":{"width":2,"height":1,"rgba":[255,0,0,255,0,0,255,255]}}"#;
    for scale in [1, 2] {
        let frame = host.frame(ir, data, 96., 32., scale as f32).unwrap();
        let cpu = inuit::software(&frame);
        assert_eq!(cpu[4 * (scale as usize - 1)], if scale == 1 { 223 } else { 191 });
        let source = Source { records: frame.records, masks: &frame.pages, pictures: &frame.images, marks: &frame.marks };
        let gpu = render(&source, 96 * scale, 32 * scale);
        assert_eq!(compare(&gpu.pixels, &cpu, 0), (0, 0), "picture at {scale}×");
    }
    let fixture = include_str!("../../../examples/effects/mesh.v7.json");
    let template = inuit_crepus::lower_for_inuit(include_str!("../../../examples/effects/mesh.inui")).unwrap();
    // Keep the target across a change to just the face table, then restore
    // the original. Neither change can be detected by comparing draws alone.
    let moved = fixture.replace("0,5,4", "0,-2,4");
    assert_ne!(fixture, moved);
    for (name, ir, w, h) in [
        ("template", template, 320, 280),
        ("crossing", fixture.to_owned(), 160, 140),
        ("moved", moved, 160, 140),
        ("restored", fixture.to_owned(), 160, 140),
        ("planes", fixture.replace("camera-[1,1,16]", "camera-[1,2.5,3.5]"), 160, 140),
        ("turned", fixture.replace("\"cornerRadius\":16", "\"rotate\":12,\"cornerRadius\":16"), 160, 140),
    ] {
        let frame = host.frame(ir.as_bytes(), b"{}", w as f32, h as f32, 1.).unwrap();
        let (draws, table) = inuit_scene::split_effects(frame.records);
        let mesh = draws.iter().find(|r| r.operation() == inuit_scene::op::MESH).unwrap();
        assert_eq!(table.iter().filter(|r| r.op == inuit_scene::op::TRIANGLE).count(), 2);
        assert_eq!(mesh.detail[1..3] == [2.5, 3.5], name == "planes");
        assert_eq!(draws.iter().any(|r| r.operation() == inuit_scene::op::BEGIN), name == "turned");
        let expected = inuit::software(&frame);
        assert!(expected.chunks_exact(4).any(|p| p[..3] == [71, 82, 236]));
        assert!(expected.chunks_exact(4).any(|p| p[..3] == [176, 232, 255]));
        let source = Source { records: frame.records, masks: &frame.pages, pictures: &frame.images, marks: &frame.marks };
        let gpu = render(&source, w, h);
        let (delta, count) = compare(&gpu.pixels, &expected, 0);
        eprintln!("mesh {name}: max RGB delta {delta}, {count} different pixels");
        assert_eq!(delta, 0);
    }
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
        largest
    };
    for (angle, scale) in [(0, 1.), (12, 1.25)] {
        let ir = format!(r##"{{"version":7,"root":[{{"kind":"stack","axis":"column","style":{{
            "width":112,"height":76,"marginLeft":24,"marginTop":32,"rotate":{angle},"cornerRadius":10,
            "backgroundColor":"#162c38","borderColor":"#ffe8b080","borderWidth":2,"classes":["border-dashed"]
        }}}}]}}"##);
        let frame = host.frame(ir.as_bytes(), b"{}", 160., 140., scale).unwrap();
        assert!(frame.records.iter().any(|r| r.operation() == inuit_scene::op::BLIT && r.color == 0xffe8b080));
        assert_eq!(frame.records.iter().any(|r| r.operation() == inuit_scene::op::BEGIN), angle != 0);
        check(&frame, (160. * scale) as u32, (140. * scale) as u32);
    }
    host.set_folder(example("examples/effects"));
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/effects/turned.inui")).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 320., 320., 1.).unwrap();
    assert_eq!(frame.records.iter().filter(|r| r.operation() == inuit_scene::op::BEGIN && r.color == 2).count(), 2);
    check(&frame, 320, 320);
    let blur = include_str!("../../../examples/effects/turned.v7.json").replace("\"rotate\":12", "\"rotate\":12,\"classes\":[\"blur-[2px]\"]");
    let frame = host.frame(blur.as_bytes(), b"{}", 160., 140., 1.).unwrap();
    check(&frame, 160, 140);
    let group = include_bytes!("../../../examples/effects/group.v7.json");
    let frame = host.frame(group, b"{}", 160., 140., 1.).unwrap();
    assert_eq!(frame.records.iter().filter(|r| r.operation() == inuit_scene::op::BEGIN).count(), 2);
    // Half-opacity red over blue must leave 127 blue, not 128. No curved edges here.
    assert_eq!(check(&frame, 160, 140), 0);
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

fn mesh_edges(render: &mut impl FnMut(&Source<'_>, u32, u32) -> inuit_gpu::Picture) {
    use inuit_scene::{DrawRecord, op};
    let screen = [0., 0., 13., 11.];
    let base = DrawRecord::fill(screen, screen, 0x162c38ff);
    let face = |id, color, [ax, ay, az, bx, by, bz, cx, cy, cz]: [f32; 9]| DrawRecord {
        op: op::TRIANGLE, extra: 1, detail: [cz, f32::from_bits(id), 0., 0.],
        ..DrawRecord::fill([ax, ay, az, bx], [by, bz, cx, cy], color)
    };
    let mut check = |name, records: &[DrawRecord]| {
        let source = Source { records, masks: &[], pictures: &[], marks: &[] };
        let mut cpu = [0; 13 * 11 * 4];
        inuit_soft::paint(records, &[], &[], &mut inuit_soft::Target {
            width: 13, height: 11, stride: 52, pixels: &mut cpu,
        });
        let gpu = render(&source, 13, 11);
        assert_eq!(compare(&gpu.pixels, &cpu, 0), (0, 0), "mesh {name}");
        move |x: usize, y: usize| {
            let i = (y * 13 + x) * 4;
            u32::from_le_bytes(cpu[i..i + 4].try_into().unwrap()).rotate_left(8)
        }
    };

    // Opposite windings share the diagonal. The centre maps to (4.5, 4.5)
    // exactly, but a fused multiply-add can move it off the edge.
    let turn = DrawRecord { op: op::BEGIN, border: 1., detail: [-4., 4., 0., 0.],
        ..DrawRecord::fill([0.8, 0.6, -0.6, 0.8], screen, 2) };
    let mesh = DrawRecord { op: op::MESH | (1 << 8), extra: 1, border: 3.5, detail: [1., 1., 16., 2.],
        ..DrawRecord::fill([0., 0., 9., 9.], [0., 0., 9., 7.], 1) };
    let clip = DrawRecord::rounded_clip([0., 0., 8., 9.], [0., 4., 0., 0.], 0);
    let red = face(1, 0xff0000ff, [-2., -2., 2., 2., -2., 2., 2., 2., 2.]);
    let blue = face(2, 0x0000ffff, [-2., -2., 2., -2., 2., 2., 2., 2., 2.]);
    for (a, b) in [(red, blue), (blue, red)] {
        let pixel = check("shared edge", &[base, turn, mesh, DrawRecord::end(), clip, a, b]);
        assert_eq!([pixel(5, 5), pixel(6, 5), pixel(7, 5)], [blue.color, a.color, red.color]);
        // Respect the mesh corner, the rounded ancestor and the rectangular clip.
        assert_eq!([pixel(5, 0), pixel(10, 4), pixel(4, 8)], [base.color; 3]);
    }

    // z = 2 + x crosses the eye. Pixel centres hit both depth planes exactly.
    let planes = DrawRecord { op: op::MESH, extra: 1, detail: [1., 2., 4., 1.],
        ..DrawRecord::fill([0.5, 0.5, 8., 8.], screen, 0) };
    let sloped = face(1, red.color, [-16., -16., -14., 16., -16., 18., 0., 16., 2.]);
    let pixel = check("depth planes", &[base, planes, sloped]);
    assert_eq!([pixel(3, 4), pixel(4, 4), pixel(6, 4), pixel(7, 4)],
        [base.color, red.color, red.color, base.color]);

    // The scaled products can round a whole flat face to the wrong side.
    // Check the centre independently: the software sampler can round too.
    for (near, far, z, u, expected) in [
        (0.1, 0.2, 0.1f32.next_down(), 0.1, base.color),
        (0.01, 0.1, 0.1f32.next_up(), 0.1, base.color),
        (0.1, 0.2, 0.1, 0.13, red.color),
        (0.01, 1.3, 1.3, 1.3, red.color),
    ] {
        let draw = DrawRecord { rect: screen, detail: [0.7, near, far, 1.], ..planes };
        let flat = face(1, red.color, [-u, -u, z, u, -u, z, 0., u, z]);
        let pixel = check("flat face at depth boundary", &[base, draw, flat]);
        assert_eq!(pixel(6, 5), expected, "z={z} in [{near}, {far}]");
    }
}

fn translucent_effects(render: &mut impl FnMut(&Source<'_>, u32, u32) -> inuit_gpu::Picture) {
    use inuit_scene::{DrawRecord, op};
    // Repeated fills expose one-byte errors otherwise hidden by the tolerance.
    for scale in [1., 2.] {
        let size = (48. * scale) as u32;
        let clip = [0., 0., size as f32, size as f32];
        let rect = [4., 3.5, 39.5, 39.5].map(|n| n * scale);
        let draw = DrawRecord { op: op::EFFECT, detail: [8.25 * scale; 4], ..DrawRecord::fill(rect, clip, 0) };
        let (from, to) = (0xff408001, 0xffd0301fu32);
        let masks = [inuit_text::MaskPage { width: 1, height: 1, pixels: &[8] }];
        let pictures = [inuit_text::RgbaPage { width: 1, height: 1, pixels: &to.to_be_bytes() }];
        let mut check = |name: &str, records: &[DrawRecord]| {
            let source = Source { records, masks: &masks, pictures: &pictures, marks: &[] };
            let gpu = render(&source, size, size);
            let mut cpu = vec![0; gpu.pixels.len()];
            inuit_soft::paint(records, &masks, &pictures, &mut inuit_soft::Target {
                pixels: &mut cpu, width: size, height: size, stride: 4 * size as usize,
            });
            let (largest, beyond) = compare(&gpu.pixels, &cpu, TOLERANCE);
            eprintln!("{scale}× {name}: {beyond} beyond tolerance, largest RGB difference {largest}");
            beyond
        };
        let mut errors = 0;
        for (name, effect) in [
            ("linear", DrawRecord::linear_gradient([0., 0., rect[2], rect[3]], from, to)),
            ("radial", DrawRecord::radial_gradient([rect[2] / 2.; 2], rect[2] / 2., from, to)),
            ("hard shadow", DrawRecord::shadow([0., 0.], 0., to)),
            ("soft shadow", DrawRecord::shadow([0., 0.], 3.25 * scale, to)),
        ] {
            let mut records = [draw; 9];
            records[8] = effect;
            errors += check(name, &records);
        }
        errors += check("fill", &[DrawRecord { op: op::RECT, color: to, ..draw }; 8]);
        // At a half-pixel edge, an approximate length can round coverage to 127 instead of 128.
        let half_edge = DrawRecord { detail: [13.125 * scale; 4], ..DrawRecord::fill(rect, clip, 0xff408010) };
        errors += check("half edge", &[half_edge; 8]);
        let bordered = DrawRecord {
            detail: [8.1 * scale; 4], border: 0.5 * scale, extra: 0x12e9ff11,
            ..DrawRecord::fill([1.75, 1.875, 37.125, 29.625].map(|n| n * scale), clip, 0xff240127)
        };
        errors += check("border", &[bordered; 8]);
        errors += check("image", &[DrawRecord { op: op::IMAGE, detail: [0., 0., 1., 1.], border: 8.25 * scale, ..draw }; 8]);
        errors += check("mask", &[DrawRecord { op: op::BLIT, ..DrawRecord::fill([4., 4., 1., 1.], clip, to) }; 8]);
        assert_eq!(errors, 0);
    }
}

fn turned_picture(render: &mut impl FnMut(&Source<'_>, u32, u32) -> inuit_gpu::Picture) {
    use inuit_scene::{DrawRecord, op};
    let view = [0., 0., 8., 8.];
    let records = [
        DrawRecord { op: op::BEGIN, detail: [0., 8., 0., 0.], border: 1.,
            ..DrawRecord::fill([0., 1., -1., 0.], view, 2) },
        DrawRecord { op: op::BEGIN, border: 0.5, ..DrawRecord::fill(view, view, 1) },
        DrawRecord { op: op::IMAGE, detail: [0.5, 0., 1., 1.], ..DrawRecord::fill([0., 0., 8., 4.], view, 0) },
        DrawRecord::end(), DrawRecord::end(),
    ];
    let pictures = [inuit_text::RgbaPage { width: 2, height: 1, pixels: &[255,0,0,255, 0,0,255,255] }];
    let source = Source { records: &records, masks: &[], marks: &[], pictures: &pictures };
    let mut cpu = [0; 8 * 8 * 4];
    inuit_soft::paint(&records, &[], &pictures, &mut inuit_soft::Target { width: 8, height: 8, stride: 32, pixels: &mut cpu });
    assert_eq!(cpu[6*4+2], 128);
    assert_eq!(cpu[7*32+6*4], 128);
    assert_eq!(compare(&render(&source, 8, 8).pixels, &cpu, TOLERANCE).1, 0);

    // A negative fraction truncates to zero, but missing texels stay clear.
    for detail in [[-1.5, 0., 4., 1.], [0., 0., 0., 1.], [0., 0., 2., -1.]] {
        let image = DrawRecord { detail, rect: [0., 0.875, 8., 3.125], ..records[2] };
        let turned = [records[0], image, DrawRecord::end()];
        for draws in [&turned[1..2], &turned[..]] {
            cpu.fill(0);
            inuit_soft::paint(draws, &[], &pictures, &mut inuit_soft::Target { width: 8, height: 8, stride: 32, pixels: &mut cpu });
            let gpu = render(&Source { records: draws, ..source }, 8, 8);
            assert_eq!(compare(&gpu.pixels, &cpu, 0), (0, 0), "{draws:?}");
        }
    }
}

fn turned_edges(render: &mut impl FnMut(&Source<'_>, u32, u32) -> inuit_gpu::Picture) {
    let mut host = host();
    for degrees in [0, 12] {
        let ir = include_str!("../../../examples/effects/turned.v7.json").replace("\"rotate\":12", &format!("\"rotate\":{degrees}"));
        let frame = host.frame(ir.as_bytes(), b"{}", 160., 140., 1.).unwrap();
        let source = Source { records: frame.records, masks: &[], pictures: &[], marks: &[] };
        let gpu = render(&source, 160, 140);
        let cpu = inuit::software(&frame);
        let (s, c) = f64::from(degrees).to_radians().sin_cos();
        let mut counts = [0; 2];
        let mut worst = [(0, 0, 0); 2];
        for (i, (a, b)) in gpu.pixels.chunks_exact(4).zip(cpu.chunks_exact(4)).enumerate() {
            let error = (0..3).map(|ch| a[ch].abs_diff(b[ch])).max().unwrap();
            if error == 0 { continue; }
            // Independently classify the 112 × 76 outer outline, radius 10.
            let x = (i % 160) as f64 + 0.5 - 80.;
            let y = (i / 160) as f64 + 0.5 - 70.;
            let u = (c*x + s*y).abs() - 46.;
            let v = (c*y - s*x).abs() - 28.;
            let distance = u.max(0.).hypot(v.max(0.)) + u.max(v).min(0.) - 10.;
            let band = usize::from(distance.abs() > 0.5);
            counts[band] += 1;
            if error > worst[band].0 { worst[band] = (error, i % 160, i / 160); }
        }
        eprintln!("{degrees}° edge/other: {counts:?} differences, worst (delta,x,y) {worst:?}");
        if worst[0].0 != 0 {
            let (_, x, y) = worst[0];
            let at = (y * 160 + x) * 4;
            eprintln!("edge BGR: CPU {:?}, GPU {:?}", &cpu[at..at+3], &gpu.pixels[at..at+3]);
        }
        assert!(worst[0].0 <= 1 && worst[1].0 <= TOLERANCE);
    }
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

#[cfg(target_os = "macos")]
fn mask_destinations(renderer: &inuit_gpu::metal::Renderer) {
    use inuit_scene::{DrawRecord, op};
    let view = [0., 0., 8., 8.];
    // Distinct neighbours expose a shifted copy and clamping at the page edge.
    let atlas = std::array::from_fn::<_, 16, _>(|i| (i * 15 + 12) as u8);
    let masks = [inuit_text::MaskPage { width: 4, height: 4, pixels: &atlas }];
    for (rect, origin, clip) in [
        ([1.75, 2.25, 2., 2.], 1., view), ([-0.75, -0.25, 2., 2.], 1., view),
        ([1.75, 2.25, 2., 2.], 2., view), ([1.75, 2.25, 2., 2.], 1., [2., 2., 1., 2.]),
        ([1., 2., 2., 2.], 1., view), ([-1., -1., 2., 2.], 1., view),
        // Reversed spans are empty only after rounding the bounds outwards.
        ([3., 3., -2., 2.], 2., view), ([3.75, 3.25, -0.25, 0.], 2., view),
        // Page edges skip missing texels. A mapped copy truncates after adding the offset.
        ([2.75, 1.75, 2., 2.], 3., view), ([2.75, 1.75, 2., 2.], -0.75, view),
        ([2.75, 1.75, 2., 2.], 1.75, view),
    ] {
        let glyph = DrawRecord { op: op::BLIT, detail: [origin, origin, 2., 2.],
            ..DrawRecord::fill(rect, clip, u32::MAX) };
        let turned = [DrawRecord { op: op::BEGIN, detail: [0., 8., 0., 0.], border: 1.,
            ..DrawRecord::fill([0., 1., -1., 0.], view, 2) }, glyph, DrawRecord::end()];
        for records in [&turned[1..2], &turned[..]] {
            let source = Source { records, masks: &masks, marks: &[], pictures: &[] };
            let mut cpu = [0; 256];
            inuit_soft::paint(records, &masks, &[], &mut inuit_soft::Target { width: 8, height: 8, stride: 32, pixels: &mut cpu });
            let gpu = renderer.render(&source, 8, 8).unwrap();
            assert_eq!(compare(&gpu.pixels, &cpu, 0), (0, 0), "{records:?}");
        }
    }
}
