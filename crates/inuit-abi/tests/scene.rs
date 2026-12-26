//! The scene of a screen as a guest's device reads it: the export describes
//! the records and the pages, the processor paints them again to the same
//! pixels, and a list of records a caller made is painted without a screen.

use inuit_abi::{inuit_export_scene, inuit_paint, inuit_render, PageExport, PaintRequest, RenderReport, RenderRequest, SceneExport, INVALID, MASK, OK, PICTURE, SCENE_VERSION};

const SCREEN: &str = include_str!("../../../examples/scene/scene.v7.json");
const CONTEXT: &str = include_str!("../../../examples/scene/context.json");
const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");

#[test]
fn scrolled_multiline_selection_matches_a_fresh_host() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":160,"height":56,"fontSize":16,"lineHeight":20}}]}"#;
    // Byte 7 falls between the e and its accent. Only two rows fit at once.
    let text = "é\n\na\ne\u{301}b\n";
    let mut fixture = Fixture::new(512 * 1024);
    for (caret, anchor) in [(0, 0), (6, 4), (7, 4), (7, 7), (10, 7), (7, 10), (11, 11)] {
        let data = serde_json::json!({"s":text,"inuit":{"fields":{"#0":{"caret":caret,"anchor":anchor}}}}).to_string();
        let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
        let frame = host.frame(ir, data.as_bytes(), 160., 140., 1.).unwrap();
        let request = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
            context: data.as_ptr(), context_len: data.len() as u32,
            ..fixture.request()
        };
        let mut export = empty();
        // SAFETY: the fixture owns the buffers and the context lives through the call.
        assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, OK);
        let color = frame.screen.nodes[1].style.color;
        let bars = |records: &[inuit_scene::DrawRecord]| records.iter().filter(|r| {
            r.operation() == inuit_scene::op::RECT && (r.color == color || r.color == (color & !255) | 63)
        }).map(|r| r.rect).collect::<Vec<_>>();
        // SAFETY: a successful export places aligned scene records in scratch.
        let records = unsafe { std::slice::from_raw_parts(fixture.scratch.as_ptr().add(export.record_offset as usize).cast(), export.records as usize) };
        let expected = bars(frame.records);
        assert!(!expected.is_empty());
        if caret == anchor { assert_eq!(expected.len(), 1); }
        if caret == 7 { assert_eq!(expected.last().unwrap()[0], 12.); }
        if matches!((caret, anchor), (10, 7) | (7, 10)) { assert_eq!(expected[0][2], 18.); }
        assert_eq!(bars(records), expected, "caret {caret}, anchor {anchor}");
    }
}

/// Everything a call needs for the fixture screen, at 160 by 140 pixels.
struct Fixture {
    scratch: Vec<u8>,
    pixels: Vec<u8>,
}

impl Fixture {
    /// A fixture with working memory of `scratch` bytes.
    fn new(scratch: usize) -> Self {
        Self { scratch: vec![0u8; scratch], pixels: vec![0u8; 160 * 140 * 4] }
    }

    fn request(&mut self) -> RenderRequest {
        RenderRequest {
            view_ir: SCREEN.as_ptr(),
            view_ir_len: SCREEN.len() as u32,
            context: CONTEXT.as_ptr(),
            context_len: CONTEXT.len() as u32,
            width: 160.0,
            height: 140.0,
            scale: 1.0,
            font: FONT.as_ptr(),
            font_len: FONT.len() as u32,
            font_index: 0,
            scratch: self.scratch.as_mut_ptr(),
            scratch_len: self.scratch.len() as u32,
            pixels: self.pixels.as_mut_ptr(),
            stride: 160 * 4,
        }
    }

    /// Draws the screen with `inuit_render` and gives the report and the pixels.
    fn draw(&mut self) -> (u32, RenderReport, Vec<u8>) {
        let request = self.request();
        let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
        // SAFETY: every buffer is alive and as long as its length says.
        let code = unsafe { inuit_render(&request, &mut report) };
        (code, report, self.pixels.clone())
    }
}

/// The blue, green, red and unused bytes of the pixel at `x` and `y`.
fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let at = (y * 160 + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2], pixels[at + 3]]
}

/// The pixels of the fixture screen that name each thing it draws.
const PLACES: [(&str, usize, usize, [u8; 4]); 9] = [
    ("the background", 4, 4, [0xf5, 0xf4, 0xf4, 0xff]),
    ("outside a rounded corner", 17, 17, [0xf5, 0xf4, 0xf4, 0xff]),
    ("the border along the top", 40, 17, [0x33, 0x33, 0xcc, 0xff]),
    ("the border along the left", 16, 32, [0x33, 0x33, 0xcc, 0xff]),
    ("the middle of the box, which the wider child fills", 40, 32, [0x00, 0xcc, 0xff, 0xff]),
    ("the last pixel the clip leaves", 63, 32, [0x00, 0xcc, 0xff, 0xff]),
    ("the pixel after the clip", 64, 32, [0xf5, 0xf4, 0xf4, 0xff]),
    ("the top left pixel of the picture, which is red", 24, 94, [0x00, 0x00, 0xff, 0xff]),
    ("the corner of the picture, which its circle leaves out", 16, 86, [0xf5, 0xf4, 0xf4, 0xff]),
];

#[test]
fn the_fixture_is_drawn_through_the_c_interface() {
    let mut fixture = Fixture::new(512 * 1024);
    let (code, report, pixels) = fixture.draw();
    assert_eq!((code, report.code, report.records, report.warnings), (OK, OK, 10, 0));
    for (what, x, y, expected) in PLACES {
        assert_eq!(pixel(&pixels, x, y), expected, "{what} at ({x}, {y})");
    }
}

#[test]
fn a_screen_with_no_end_is_refused_before_its_document_is_read() {
    // An infinite height or width is not a size, and the answer is INVALID and
    // not the fault of the document, which is malformed here.
    let malformed = b"{";
    for (width, height) in [(160.0, f32::INFINITY), (f32::INFINITY, 140.0), (1.0e30, 1.0e30)] {
        let mut fixture = Fixture::new(64 * 1024);
        let mut request = fixture.request();
        request.view_ir = malformed.as_ptr();
        request.view_ir_len = malformed.len() as u32;
        request.width = width;
        request.height = height;
        let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
        // SAFETY: every buffer is alive and as long as its length says.
        assert_eq!(unsafe { inuit_render(&request, &mut report) }, INVALID, "a width of {width} and a height of {height}");
        let mut export = empty();
        // SAFETY: every buffer is alive and as long as its length says.
        assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, INVALID, "a width of {width} and a height of {height}");
    }
}

#[test]
fn the_export_reports_the_warnings_of_the_screen_as_its_render_does() {
    // A style Inuit does not draw is a warning, and the export says so as many
    // times as the render does.
    let ir = r##"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"width":48.0,"height":32.0,"unknownStyle":1}}]}"##;
    let context = b"{}";
    let mut scratch = vec![0u8; 512 * 1024];
    let mut pixels = vec![0u8; 160 * 140 * 4];
    let request = RenderRequest {
        view_ir: ir.as_ptr(),
        view_ir_len: ir.len() as u32,
        context: context.as_ptr(),
        context_len: context.len() as u32,
        width: 160.0,
        height: 140.0,
        scale: 1.0,
        font: FONT.as_ptr(),
        font_len: FONT.len() as u32,
        font_index: 0,
        scratch: scratch.as_mut_ptr(),
        scratch_len: scratch.len() as u32,
        pixels: pixels.as_mut_ptr(),
        stride: 160 * 4,
    };
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    // SAFETY: every buffer is alive and as long as its length says.
    assert_eq!(unsafe { inuit_render(&request, &mut report) }, OK);
    assert_eq!(report.warnings, 1);
    let mut export = empty();
    // SAFETY: every buffer is alive and as long as its length says.
    assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, OK);
    assert_eq!(export.warnings, report.warnings, "the export of a scene counts the warnings of the screen as its render does");
}

#[test]
fn the_exported_scene_is_painted_to_the_same_pixels() {
    let mut fixture = Fixture::new(512 * 1024);
    let (code, _, drawn) = fixture.draw();
    assert_eq!(code, OK);
    let request = fixture.request();
    let mut export = empty();
    // SAFETY: every buffer is alive and as long as its length says.
    assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, OK);
    assert_eq!((export.size, export.version), (68, 3));
    assert_eq!((export.width, export.height, export.scale), (160, 140, 1.0));
    assert_eq!((export.records, export.record_size, export.page_size), (10, 64, 32));
    // A page of glyph masks for "Hello", and one page for the picture.
    assert!(export.masks >= 1, "{} pages of masks", export.masks);
    assert_eq!(export.pictures, 1);
    let used = export.used as usize;
    assert!(used > 0 && used <= fixture.scratch.len(), "the scene used {used} bytes");

    // Every record and every page lies inside the working memory.
    let scratch = &fixture.scratch;
    let records = &scratch[export.record_offset as usize..][..export.records as usize * 64];
    let descriptions = &scratch[export.page_offset as usize..][..(export.masks + export.pictures) as usize * 32];
    for at in 0..descriptions.len() / 32 {
        let description: PageExport = read_page(&descriptions[at * 32..]);
        let end = description.offset as usize + description.length as usize;
        assert!(end <= export.used as usize, "page {at} ends at {end}");
        let last = at == descriptions.len() / 32 - 1;
        assert_eq!(description.format, if last { PICTURE } else { MASK });
        assert_eq!(description.stride as u64 * description.height as u64 <= description.length as u64, true);
    }

    // The processor paints the described scene, from the working memory and
    // nothing else, to the pixels `inuit_render` drew.
    let mut painted = vec![0u8; 160 * 140 * 4];
    let paint = PaintRequest {
        records: records.as_ptr(),
        records_len: records.len() as u32,
        pages: descriptions.as_ptr() as *const PageExport,
        masks: export.masks,
        pictures: export.pictures,
        base: scratch.as_ptr(),
        base_len: scratch.len() as u32,
        pixels: painted.as_mut_ptr(),
        stride: 160 * 4,
        width: 160,
        height: 140,
    };
    let mut count = 0;
    // SAFETY: every pointer names bytes inside the buffers it was taken from.
    assert_eq!(unsafe { inuit_paint(&paint, &mut count) }, OK);
    // Nine draws and the rounded parent's clip.
    assert_eq!(count, 10);
    assert_eq!(painted, drawn);
}

#[test]
fn inline_pictures_follow_their_rows_on_host_and_cached_guest() {
    use inuit_abi::{inuit_render_cached, RenderCache};
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"row","children":[
        {"kind":"forEach","bind":"rows","itemName":"row","itemBody":[
            {"kind":"image","srcBind":"row.photo","style":{"width":32,"height":32}}
        ]}]}]}"#;
    let host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let mut live = inuit::ScreenFrames::from_ir(host, ir.to_vec(), br#"{"rows":[]}"#).unwrap();
    let mut fixture = Fixture::new(512 * 1024);
    let mut bytes = vec![0; FONT.len() + 128 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let [red, green, blue, yellow] = [[255, 0, 0], [0, 255, 0], [0, 0, 255], [255, 255, 0]];
    for colors in [[red, green, blue], [blue, red, green], [blue, yellow, green]] {
        let rows = colors.map(|[r, g, b]| serde_json::json!({"photo":{"width":1,"height":1,"rgba":[r,g,b,255]}}));
        let data = serde_json::to_vec(&serde_json::json!({"rows":rows})).unwrap();
        live.handle().set_data(&data).unwrap();
        let mut host_pixels = Vec::new();
        live.show(&[], 160., 140., 1., &mut |frame| host_pixels = inuit::software(frame)).unwrap();
        let req = RenderRequest { view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
            context: data.as_ptr(), context_len: data.len() as u32, ..fixture.request() };
        // SAFETY: the fixture, documents and separate cache storage outlive the call.
        assert_eq!(unsafe { inuit_render_cached(&req, &mut RenderReport::default(), &mut cache) }, OK);
        let sample = |pixels: &[u8]| [16, 48, 80].map(|x| pixel(pixels, x, 16));
        let expected = colors.map(|[r, g, b]| [b, g, r, 255]);
        assert_eq!((sample(&host_pixels), sample(&fixture.pixels)), (expected, expected));
        assert!(host_pixels == fixture.pixels);
    }
}

#[test]
fn inline_pictures_can_paint_out_of_lowering_order() {
    // Siblings are stored together, so the blue picture is visited before
    // the red one inside the nested stack, even though red was read first.
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"row","alignItems":"start","children":[
        {"kind":"stack","axis":"row","children":[{"kind":"image","srcBind":"red"}]},
        {"kind":"image","srcBind":"blue"}
    ]}]}"#;
    let data = br#"{"red":{"width":2,"height":1,"rgba":[255,0,0,255,255,0,0,255]},
        "blue":{"width":1,"height":1,"rgba":[0,0,255,255]}}"#;
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let frame = host.frame(ir, data, 160., 140., 1.).unwrap();
    let mut f = Fixture::new(512 * 1024);
    let req = RenderRequest { view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
        context: data.as_ptr(), context_len: data.len() as u32, ..f.request() };
    // SAFETY: the documents and fixture buffers are disjoint and live through the call.
    assert_eq!(unsafe { inuit_render(&req, &mut RenderReport::default()) }, OK);
    let red = [0, 0, 255, 255];
    assert_eq!([0, 1, 2, 3].map(|x| pixel(&f.pixels, x, 0)), [red, red, [255, 0, 0, 255], [255; 4]]);
    assert!(inuit::software(&frame) == f.pixels);
}

#[test]
fn inline_bindings_and_files_can_share_a_name() {
    // The context also reads a filename from the first node's srcBind.
    // Give both readers the same buffer to exercise that exact alias.
    let doc = br#"{"version":7,"sixteen":{"png":{"width":1,"height":1,"rgba":[255,0,0,255]}},
        "root":[{"kind":"stack","axis":"row","alignItems":"start","children":[
            {"kind":"image","srcBind":"sixteen.png","style":{"width":16,"height":16}},
            {"kind":"image","srcBind":"root[0].children[0].srcBind"},
            {"kind":"image","srcBind":"sixteen.png"},
            {"kind":"image","src":"sixteen.png","style":{"width":16,"height":16}}
        ]}]}"#;
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    host.set_folder(concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/pictures"));
    let frame = host.frame(doc, doc, 160., 140., 1.).unwrap();
    assert_eq!(frame.screen.images.len(), 2);
    assert!(frame.screen.images.iter().all(|image| image.name == "sixteen.png"));
    assert!(frame.screen.nodes[2..].iter().all(|node| node.src == "sixteen.png"));
    assert_eq!(frame.images.len(), 3);
    assert_eq!([2, 3, 4, 5].map(|i| frame.layout.nodes[i].rect.w), [16., 96., 1., 16.]);
    let pages: Vec<_> = frame.records.iter().filter(|r| r.operation() == inuit_scene::op::IMAGE)
        .map(|r| r.extra).collect();
    assert_eq!(pages, [0, 2, 1, 2]);
    let mut f = Fixture::new(512 * 1024);
    let data = doc.to_vec();
    let req = RenderRequest { view_ir: doc.as_ptr(), view_ir_len: doc.len() as u32,
        context: data.as_ptr(), context_len: data.len() as u32, ..f.request() };
    // SAFETY: the documents and fixture buffers are disjoint and live through the call.
    assert_eq!(unsafe { inuit_render(&req, &mut RenderReport::default()) }, OK);
    let red = [0, 0, 255, 255];
    // The unavailable file takes no space, leaving the 1px alias at x=16.
    let sample = |pixels: &[u8]| [8, 16, 17, 24].map(|x| pixel(pixels, x, 0));
    let expected = [red, red, [255; 4], [255; 4]];
    assert_eq!(sample(&f.pixels), expected);
    f.pixels.fill(0);
    let req = RenderRequest { pixels: f.pixels.as_mut_ptr(), ..req };
    let mut bytes = vec![0; FONT.len() + 128 * 1024];
    let mut cache = inuit_abi::RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    // SAFETY: the fixture and the separate cache storage outlive the call.
    assert_eq!(unsafe { inuit_abi::inuit_render_cached(&req, &mut RenderReport::default(), &mut cache) }, OK);
    assert_eq!(sample(&f.pixels), expected);
}

#[test]
fn a_bound_path_exports_a_mask_and_replays_with_its_parent_clip() {
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"column","alignItems":"start",
        "style":{"width":8,"height":12,"overflowHidden":true},"children":[
        {"kind":"image","srcBind":"icon","style":{"width":12,"height":12,"foregroundColor":"#ff0000"}}]}]}"##;
    let data = br#"{"icon":"path:v1:M 0 0 L 12 0 L 0 12 Z"}"#;
    let mut f = Fixture::new(128 * 1024);
    let req = RenderRequest { view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
        context: data.as_ptr(), context_len: data.len() as u32, ..f.request() };
    let mut scene = empty();
    // SAFETY: the documents and the fixture's buffers live through both calls.
    assert_eq!(unsafe { inuit_export_scene(&req, &mut scene) }, OK);
    assert_eq!((scene.records, scene.masks, scene.pictures), (2, 1, 0));
    let page = read_page(&f.scratch[scene.page_offset as usize..]);
    assert_eq!((page.format, page.width, page.height), (MASK, 12, 12));
    let paint = PaintRequest {
        records: f.scratch[scene.record_offset as usize..].as_ptr(), records_len: scene.records * scene.record_size,
        pages: &page, masks: 1, pictures: 0, base: f.scratch.as_ptr(), base_len: scene.used,
        pixels: req.pixels, stride: req.stride, width: scene.width, height: scene.height,
    };
    // SAFETY: the exported ranges lie in scratch, separate from the output.
    assert_eq!(unsafe { inuit_paint(&paint, &mut 0) }, OK);
    assert_eq!(pixel(&f.pixels, 7, 1), [0, 0, 255, 255]);
    assert_eq!(pixel(&f.pixels, 8, 1), [255; 4]);
    assert_eq!(pixel(&f.pixels, 7, 9), [255; 4]);
}

#[test]
fn path_image_classes_export_and_replay_evenodd_and_centered_round_strokes() {
    let red = [0, 0, 255, 255];
    let white = [255; 4];
    // Both squares wind the same way. Samples name the center, filled ring,
    // outside/inside halves of the outer stroke, and its round outer corner.
    let places = [(8, 8), (4, 4), (1, 4), (2, 4), (1, 1)];
    for (classes, expected) in [
        ("[]", [red, red, white, red, white]),
        (r#"["[fill-rule:evenodd]"]"#, [white, red, white, red, white]),
        (r#"["[stroke-width:2px]"]"#, [white, white, red, red, [64, 64, 255, 255]]),
    ] {
        let ir = format!(r##"{{"version":7,"root":[{{"kind":"image",
            "src":"path:v1:M 2 2 L 14 2 L 14 14 L 2 14 Z M 6 6 L 10 6 L 10 10 L 6 10 Z",
            "style":{{"width":16,"height":16,"foregroundColor":"#ff0000","classes":{classes}}}}}]}}"##);
        let mut f = Fixture::new(128 * 1024);
        let req = RenderRequest { view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, ..f.request() };
        let mut scene = empty();
        // SAFETY: the document and the fixture's buffers live through both calls.
        assert_eq!(unsafe { inuit_export_scene(&req, &mut scene) }, OK, "{classes}");
        assert_eq!((scene.records, scene.masks, scene.pictures, scene.warnings), (2, 1, 0, 0), "{classes}");
        let page = read_page(&f.scratch[scene.page_offset as usize..]);
        assert_eq!((page.format, page.width, page.height), (MASK, 16, 16));
        let paint = PaintRequest {
            records: f.scratch[scene.record_offset as usize..].as_ptr(), records_len: scene.records * scene.record_size,
            pages: &page, masks: 1, pictures: 0, base: f.scratch.as_ptr(), base_len: scene.used,
            pixels: req.pixels, stride: req.stride, width: scene.width, height: scene.height,
        };
        // SAFETY: the exported ranges lie in scratch, separate from the output.
        assert_eq!(unsafe { inuit_paint(&paint, &mut 0) }, OK, "{classes}");
        for ((x, y), expected) in places.into_iter().zip(expected) {
            assert_eq!(pixel(&f.pixels, x, y), expected, "{classes} at ({x}, {y})");
        }
    }
}

#[test]
fn the_export_names_the_room_it_needed_when_the_export_itself_runs_out() {
    let mut fixture = Fixture::new(512 * 1024);
    let request = fixture.request();
    let mut export = empty();
    // SAFETY: every buffer is alive and as long as its length says.
    assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, OK);
    // One byte less than the scene needs: the export runs out of room while
    // it writes the descriptions of the pages, after the screen was read.
    let mut short = Fixture::new(export.used as usize - 1);
    let request = short.request();
    let mut export = empty();
    // SAFETY: every buffer is alive and as long as its length says.
    assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, inuit_abi::NO_ROOM);
    assert!(export.needed > 0, "the export says how much room it needed");
}

#[test]
fn rectangular_overflow_keeps_the_plain_record_format() {
    let ir = SCREEN.replace("\"cornerRadius\":8.0", "\"cornerRadius\":0.0").replace("rounded-lg", "rounded-none");
    let mut fixture = Fixture::new(512 * 1024);
    let mut request = fixture.request();
    request.view_ir = ir.as_ptr();
    request.view_ir_len = ir.len() as u32;
    let mut export = empty();
    // SAFETY: the request borrows the live fixture and IR.
    assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, OK);
    assert_eq!((export.version, export.records, export.record_size), (1, 9, 64));
    let start = export.record_offset as usize;
    for record in fixture.scratch[start..start + 9 * 64].chunks_exact(64) {
        assert!(matches!(record[..4], [1..=3, 0, 0, 0]));
    }
}

#[test]
fn blur_replay_checks_space_before_touching_pixels() {
    use inuit_abi::{inuit_paint_with_scratch, inuit_render_cached, RenderCache, NO_ROOM};
    let ir = include_bytes!("../../../examples/effects/blur.v7.json");
    let mut fixture = Fixture::new(1024 * 1024);
    let mut request = fixture.request();
    request.view_ir = ir.as_ptr();
    request.view_ir_len = ir.len() as u32;
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let mut export = empty();
    // SAFETY: the fixture owns both buffers throughout the calls.
    unsafe {
        assert_eq!(inuit_render(&request, &mut report), OK);
        assert_eq!(inuit_export_scene(&request, &mut export), OK);
    }
    assert_eq!((export.version, export.record_size, export.warnings), (4, 64, 0));
    // Three width-nine moving averages across the black edge at x = 32.
    for (x, grey) in [(19, 255), (25, 236), (31, 138), (32, 117), (42, 1), (44, 0)] {
        assert_eq!(pixel(&fixture.pixels, x, 70), [grey, grey, grey, 255], "x={x}");
    }
    let mut pixels = vec![51; fixture.pixels.len()];
    let paint = PaintRequest {
        records: fixture.scratch[export.record_offset as usize..].as_ptr(), records_len: export.records * 64,
        pages: core::ptr::null(), masks: 0, pictures: 0, base: core::ptr::null(), base_len: 0,
        pixels: pixels.as_mut_ptr(), stride: 640, width: 160, height: 140,
    };
    let needed = 4 * 88 * 89;
    let mut work = vec![71; needed as usize + 2];
    let ptr = work[1..].as_mut_ptr();
    let mut count = 0;
    // SAFETY: separate live buffers. The first and last bytes guard the loan.
    unsafe {
        assert_eq!(inuit_paint(&paint, &mut count), NO_ROOM);
        assert_eq!(count, needed);
        assert_eq!(inuit_paint_with_scratch(&paint, &mut count, ptr, needed - 1), NO_ROOM);
        assert_eq!(count, needed);
        assert!(pixels.iter().all(|&p| p == 51) && work.iter().all(|&b| b == 71));
        assert_eq!(inuit_paint_with_scratch(&paint, &mut count, ptr, needed), OK);
        assert_eq!(count, export.records);
        assert_eq!(pixels, fixture.pixels);
        assert_eq!((work[0], work[needed as usize + 1]), (71, 71));
        pixels.fill(51);
        request.pixels = pixels.as_mut_ptr();
        let mut data = vec![0; FONT.len() + 256 * 1024];
        let mut cache = RenderCache { data: data.as_mut_ptr(), len: data.len() as u32, ..Default::default() };
        assert_eq!(inuit_render_cached(&request, &mut report, &mut cache), OK);
        assert_eq!(pixels, fixture.pixels);
        pixels.fill(51);
        request.scratch_len = export.used + needed - 1;
        assert_eq!(inuit_render(&request, &mut report), NO_ROOM);
        assert_eq!(report.needed, export.used + needed);
        assert!(pixels.iter().all(|&p| p == 51));
    }
}

#[test]
fn the_ninth_group_warns_but_keeps_its_content() {
    let mut node = r##"{"kind":"stack","axis":"row","style":{"width":40,"height":40,"backgroundColor":"#ff0000"}}"##.to_string();
    for _ in 0..9 {
        node = format!(r#"{{"kind":"stack","axis":"column","style":{{"opacity":0.95}},"children":[{node}]}}"#);
    }
    let ir = format!(r#"{{"version":7,"root":[{node}]}}"#);
    let mut fixture = Fixture::new(512 * 1024);
    let mut request = fixture.request();
    request.view_ir = ir.as_ptr();
    request.view_ir_len = ir.len() as u32;
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    // SAFETY: the fixture owns both buffers and the IR remains alive.
    assert_eq!(unsafe { inuit_render(&request, &mut report) }, OK);
    assert_eq!((report.warnings, report.records), (1, 18));
    let [b, g, r, _] = pixel(&fixture.pixels, 5, 5);
    // Eight rounded steps: 255 → 242 → 230 → 219 → 208 → 198 → 188 → 179 → 170.
    assert_eq!((b, g, r), (85, 85, 255));
}

#[test]
fn excessive_or_nested_blur_keeps_the_child_and_its_opacity() {
    for (outer, inner) in [("blur-none", "blur-[65px]"), ("blur-sm", "blur-md")] {
        let ir = format!(r##"{{"version":7,"root":[{{"kind":"stack","axis":"column","style":{{"classes":["{outer}"]}},"children":[{{"kind":"stack","axis":"row","style":{{"width":80,"height":80,"opacity":0.5,"classes":["{inner}"],"backgroundColor":"#ff0000"}}}}]}}]}}"##);
        let mut fixture = Fixture::new(512 * 1024);
        let mut request = fixture.request();
        request.view_ir = ir.as_ptr();
        request.view_ir_len = ir.len() as u32;
        let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
        // SAFETY: the IR and the fixture own the buffers throughout the call.
        assert_eq!(unsafe { inuit_render(&request, &mut report) }, OK);
        assert_eq!(report.warnings, 1);
        assert_eq!(pixel(&fixture.pixels, 40, 40), [127, 127, 255, 255]);
    }
}

#[test]
fn perspective_mesh_replays_and_rejects_bad_faces_before_the_background() {
    let ir = include_bytes!("../../../examples/effects/mesh.v7.json");
    let mut fixture = Fixture::new(512 * 1024);
    let mut request = fixture.request();
    request.view_ir = ir.as_ptr();
    request.view_ir_len = ir.len() as u32;
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let mut export = empty();
    // SAFETY: the fixture owns the live buffers through both calls.
    unsafe {
        assert_eq!(inuit_render(&request, &mut report), OK);
        assert_eq!(inuit_export_scene(&request, &mut export), OK);
    }
    assert_eq!((export.version, export.record_size, export.warnings), (6, 64, 0));
    assert_eq!(pixel(&fixture.pixels, 0, 0), [56, 44, 22, 255]);
    assert_eq!(pixel(&fixture.pixels, 60, 70), [71, 82, 236, 255]);
    assert_eq!(pixel(&fixture.pixels, 100, 70), [176, 232, 255, 255]);

    let start = export.record_offset as usize;
    let end = start + export.records as usize * 64;
    let mut words: Vec<u32> = fixture.scratch[start..end].chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let mesh = words.chunks_exact(16).position(|r| r[0] & 255 == 9).unwrap() * 16;
    assert_eq!(words[mesh + 2..mesh + 6], [16., 22., 128., 96.].map(f32::to_bits));
    assert_eq!(words[mesh + 10..mesh + 14], [1., 1., 16., 2.].map(f32::to_bits));
    assert_eq!(words[mesh + 14], 1);
    assert_eq!(words[mesh + 15], 16f32.to_bits());
    let table = words.chunks_exact(16).position(|r| matches!(r[0], 5 | 6 | 10)).unwrap();
    let first = (table + words[mesh + 1] as usize) * 16;
    let last = first + 16;
    assert_eq!(last + 16, words.len());
    for face in [first, last] {
        assert_eq!((words[face], words[face + 14]), (10, 1));
        assert_ne!(words[face + 11], 0);
    }
    assert_ne!(words[first + 11], words[last + 11]);

    let replay = |words: &[u32], pixels: &mut [u8]| {
        let mut count = 0;
        let paint = PaintRequest {
            records: words.as_ptr().cast(), records_len: core::mem::size_of_val(words) as u32,
            pages: core::ptr::null(), masks: 0, pictures: 0, base: core::ptr::null(), base_len: 0,
            pixels: pixels.as_mut_ptr(), stride: 640, width: 160, height: 140,
        };
        // SAFETY: the slices hold aligned records and the full target.
        (unsafe { inuit_paint(&paint, &mut count) }, count)
    };
    let mut pixels = vec![0; fixture.pixels.len()];
    assert_eq!(replay(&words, &mut pixels), (OK, export.records));
    assert!(pixels == fixture.pixels);
    pixels.fill(37);
    assert_eq!(replay(&words[..last], &mut pixels), (INVALID, 0));
    for (at, bits, expected) in [
        (mesh + 14, 701, (inuit_abi::UNSUPPORTED, 701)),
        (last + 14, 702, (inuit_abi::UNSUPPORTED, 702)),
        (mesh + 1, u32::MAX, (INVALID, 0)),
        (mesh + 11, 16f32.to_bits(), (INVALID, 0)),
        (mesh + 13, 0, (INVALID, 0)),
        (mesh + 13, 1.5f32.to_bits(), (INVALID, 0)),
        (mesh + 13, 65f32.to_bits(), (INVALID, 0)),
        (last + 1, 0xec52_47fe, (INVALID, 0)),
        (last + 2, 4097f32.to_bits(), (INVALID, 0)),
        (last + 10, f32::NAN.to_bits(), (INVALID, 0)),
        (last + 11, 0, (INVALID, 0)),
        (last + 12, 1, (INVALID, 0)),
    ] {
        let old = core::mem::replace(&mut words[at], bits);
        assert_eq!(replay(&words, &mut pixels), expected, "word {at} = {bits}");
        words[at] = old;
    }
    words[mesh + 13] = 1f32.to_bits();
    words[last + 11] = 0; // Even an unreferenced slot must be valid.
    assert_eq!(replay(&words, &mut pixels), (INVALID, 0));
    assert!(pixels.iter().all(|p| *p == 37));

    fixture.pixels.fill(37);
    request.scratch_len = end as u32 - 1;
    // SAFETY: only the advertised length of the live scratch buffer shrank.
    unsafe {
        assert_eq!(inuit_export_scene(&request, &mut export), inuit_abi::NO_ROOM);
        assert_eq!(inuit_render(&request, &mut report), inuit_abi::NO_ROOM);
    }
    assert!(export.needed > request.scratch_len && report.needed > request.scratch_len);
    assert_eq!((export.records, export.record_offset, export.page_offset, export.used), (0, 0, 0, 0));
    assert!(fixture.pixels.iter().all(|p| *p == 37));
}

#[test]
fn turned_card_replays_and_rejects_malformed_inverse_maps() {
    let ir = include_bytes!("../../../examples/effects/turned.v7.json");
    let mut fixture = Fixture::new(512 * 1024);
    let mut request = fixture.request();
    request.view_ir = ir.as_ptr();
    request.view_ir_len = ir.len() as u32;
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let mut export = empty();
    // SAFETY: the fixture owns the live buffers through both calls.
    unsafe {
        assert_eq!(inuit_render(&request, &mut report), OK);
        assert_eq!(inuit_export_scene(&request, &mut export), OK);
    }
    assert_eq!((export.version, export.record_size, export.warnings), (5, 64, 0));
    assert_eq!(pixel(&fixture.pixels, 80, 70), [176, 232, 255, 255]);
    assert_eq!(pixel(&fixture.pixels, 48, 31), [71, 82, 236, 255]);
    assert_eq!(pixel(&fixture.pixels, 126, 34), [56, 44, 22, 255]);
    let start = export.record_offset as usize;
    let len = export.records as usize * 64;
    let mut words: Vec<u32> = fixture.scratch[start..start + len].chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let begins: Vec<_> = words.chunks_exact(16).enumerate().filter(|(_, r)| r[0] & 255 == 7 && r[1] == 2)
        .map(|(i, _)| i * 16).collect();
    assert_eq!(begins.len(), 2);
    let mut pixels = vec![0; fixture.pixels.len()];
    let mut count = 0;
    let mut replay = |words: &[u32], pixels: &mut [u8]| {
        let paint = PaintRequest {
            records: words.as_ptr().cast(), records_len: len as u32, pages: core::ptr::null(),
            masks: 0, pictures: 0, base: core::ptr::null(), base_len: 0,
            pixels: pixels.as_mut_ptr(), stride: 640, width: 160, height: 140,
        };
        // SAFETY: the slices hold whole aligned records and the full target.
        (unsafe { inuit_paint(&paint, &mut count) }, count)
    };
    assert_eq!(replay(&words, &mut pixels), (OK, export.records));
    assert!(pixels == fixture.pixels);
    pixels.fill(37);
    let begin = begins[1];
    words[begin + 1] = 702;
    assert_eq!(replay(&words, &mut pixels), (inuit_abi::UNSUPPORTED, 702));
    words[begin + 1] = 2;
    for (offset, bits) in [(10, f32::NAN.to_bits()), (12, 1), (13, 1)] {
        let old = core::mem::replace(&mut words[begin + offset], bits);
        assert_eq!(replay(&words, &mut pixels).0, INVALID);
        words[begin + offset] = old;
    }
    words[begin+2..begin+6].fill(0);
    assert_eq!(replay(&words, &mut pixels).0, INVALID);
    assert!(pixels.iter().all(|p| *p == 37));
}

#[test]
fn groups_replay_once_and_refuse_bad_pairs_before_painting() {
    let ir = include_bytes!("../../../examples/effects/group.v7.json");
    let mut fixture = Fixture::new(512 * 1024);
    let mut request = fixture.request();
    request.view_ir = ir.as_ptr();
    request.view_ir_len = ir.len() as u32;
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let mut export = empty();
    // SAFETY: the fixture owns the buffers through both calls.
    unsafe {
        assert_eq!(inuit_render(&request, &mut report), OK);
        assert_eq!(inuit_export_scene(&request, &mut export), OK);
    }
    assert_eq!((export.version, export.record_size, export.warnings), (4, 64, 0));
    for (x, y) in [(10, 10), (135, 62)] {
        assert_eq!(pixel(&fixture.pixels, x, y), [127, 0, 128, 255]);
    }
    assert_eq!(pixel(&fixture.pixels, 40, 90), [191, 64, 0, 255]);
    assert_eq!(pixel(&fixture.pixels, 40, 120), [0, 255, 255, 255]);
    let start = export.record_offset as usize;
    let len = export.records as usize * 64;
    let mut words: Vec<u32> = fixture.scratch[start..start + len].chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let begin = words.chunks_exact(16).position(|r| r[0] == 7).unwrap() * 16;
    let mut pixels = vec![0; fixture.pixels.len()];
    let mut paint = PaintRequest {
        records: words.as_ptr().cast(), records_len: len as u32, pages: core::ptr::null(),
        masks: 0, pictures: 0, base: core::ptr::null(), base_len: 0,
        pixels: pixels.as_mut_ptr(), stride: 640, width: 160, height: 140,
    };
    let mut count = 0;
    // SAFETY: both vectors stay allocated and aligned during the calls.
    unsafe {
        assert_eq!(inuit_paint(&paint, &mut count), OK);
        assert_eq!(pixels, fixture.pixels);
        pixels.fill(0);
        assert_eq!(inuit_abi::inuit_paint_with_scratch(&paint, &mut count, core::ptr::null_mut(), 0), OK);
        assert_eq!(pixels, fixture.pixels);
        pixels.fill(37);
        let end = words.chunks_exact(16).position(|r| r[0] == 8).unwrap() * 16;
        for reserved in [begin + 10, end + 2, end + 15] {
            words[reserved] = (-0.0_f32).to_bits();
            paint.records = words.as_ptr().cast();
            assert_eq!(inuit_paint(&paint, &mut count), INVALID, "word {reserved}");
            words[reserved] = 0;
        }
        words[begin + 1] = 712;
        paint.records = words.as_ptr().cast();
        assert_eq!(inuit_paint(&paint, &mut count), inuit_abi::UNSUPPORTED);
        assert_eq!(count, 712);
        words[begin + 1] = 1;
        paint.records = words.as_ptr().cast();
        paint.records_len = (begin + 16) as u32 * 4;
        assert_eq!(inuit_paint(&paint, &mut count), INVALID);
        assert!(pixels.iter().all(|p| *p == 37));
    }
}

#[test]
fn nested_scrolled_clips_replay_and_reject_unknown_or_cyclic_shapes() {
    let ir = include_bytes!("../../../examples/effects/rounded.v7.json");
    let context = include_bytes!("../../../examples/effects/scrolled.json");
    let mut fixture = Fixture::new(512 * 1024);
    let mut request = fixture.request();
    request.view_ir = ir.as_ptr();
    request.view_ir_len = ir.len() as u32;
    request.context = context.as_ptr();
    request.context_len = context.len() as u32;
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let mut export = empty();
    // SAFETY: the fixture owns both buffers for the duration of both calls.
    unsafe {
        assert_eq!(inuit_render(&request, &mut report), OK);
        assert_eq!(inuit_export_scene(&request, &mut export), OK);
    }
    assert_eq!((export.version, export.record_size), (3, 64));
    for (x, y) in [(5, 5), (99, 1), (1, 94)] {
        assert_eq!(pixel(&fixture.pixels, x, y), [64, 48, 32, 255]);
    }
    assert_eq!(pixel(&fixture.pixels, 40, 39), [16, 140, 72, 255]);
    assert_eq!(pixel(&fixture.pixels, 40, 40), [255, 153, 0, 255]);
    assert_eq!(pixel(&fixture.pixels, 40, 110), [255; 4]); // Disjoint child leaves the screen white.
    let start = export.record_offset as usize;
    let len = export.records as usize * 64;
    let mut words: Vec<u32> = fixture.scratch[start..start + len].chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let table = words.len() - 48;
    assert_eq!(&words[table..table+6], &[6, 1, 0, 0, 120f32.to_bits(), 96f32.to_bits()]);
    assert_eq!(&words[table+6..table+10], &[28f32.to_bits(); 4]);
    assert_eq!([14, 30, 46].map(|i| words[table+i]), [0, 1, 2]);
    let mut pixels = vec![0; fixture.pixels.len()];
    let mut paint = PaintRequest {
        records: words.as_ptr().cast(), records_len: len as u32,
        pages: core::ptr::null(), masks: 0, pictures: 0, base: core::ptr::null(), base_len: 0,
        pixels: pixels.as_mut_ptr(), stride: 640, width: 160, height: 140,
    };
    let mut count = 0;
    // SAFETY: the vectors remain allocated and aligned throughout replay.
    unsafe {
        assert_eq!(inuit_paint(&paint, &mut count), OK);
        assert_eq!(pixels, fixture.pixels);
        pixels.fill(37);
        for reserved in [table + 13, table + 15] {
            words[reserved] = (-0.0_f32).to_bits();
            paint.records = words.as_ptr().cast();
            assert_eq!(inuit_paint(&paint, &mut count), INVALID, "word {reserved}");
            words[reserved] = 0;
        }
        words[table + 30] = 2;
        paint.records = words.as_ptr().cast();
        assert_eq!(inuit_paint(&paint, &mut count), INVALID);
        words[table + 30] = 1;
        words[table + 1] = 713;
        paint.records = words.as_ptr().cast();
        assert_eq!(inuit_paint(&paint, &mut count), inuit_abi::UNSUPPORTED);
        assert_eq!(count, 713);
        assert!(pixels.iter().all(|p| *p == 37));
    }
}

#[test]
fn gradients_and_shadow_replay_and_are_checked_before_painting() {
    let ir = include_bytes!("../../../examples/effects/clipped.v7.json");
    let mut fixture = Fixture::new(512 * 1024);
    let mut request = fixture.request();
    request.view_ir = ir.as_ptr();
    request.view_ir_len = ir.len() as u32;
    request.context_len = 2;
    request.context = b"{}".as_ptr();
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let mut export = empty();
    // SAFETY: the fixture owns all buffers for both calls.
    unsafe {
        assert_eq!(inuit_render(&request, &mut report), OK);
        assert_eq!(inuit_export_scene(&request, &mut export), OK);
    }
    assert_eq!((export.version, export.record_size, export.warnings), (2, 64, 0));
    assert_eq!(pixel(&fixture.pixels, 8, 8), [0x45, 0x30, 0x28, 255]);
    assert_eq!(pixel(&fixture.pixels, 42, 9), [0x90, 0xd0, 0xff, 255]);
    assert_ne!(pixel(&fixture.pixels, 111, 32), pixel(&fixture.pixels, 112, 32));
    assert_ne!(pixel(&fixture.pixels, 24, 32), pixel(&fixture.pixels, 96, 32));
    let start = export.record_offset as usize;
    let len = export.records as usize * 64;
    let mut words: Vec<u32> = fixture.scratch[start..start + len].chunks_exact(4)
        .map(|b| u32::from_le_bytes(b.try_into().unwrap())).collect();
    let table = words.len() - 48;
    assert_eq!(&words[table..table + 8], &[5, 1, 0, 0, 128f32.to_bits(), 60f32.to_bits(), 0xf0445580, 0x4080ffff]);
    assert_eq!(&words[table + 16..table + 24], &[5, 2, (-3.5f32).to_bits(), 5f32.to_bits(), 9f32.to_bits(), 0, 0x100522cc, 0]);
    assert_eq!(&words[table + 32..table + 40], &[5, 3, 48f32.to_bits(), 20f32.to_bits(), 20f32.to_bits(), 0, 0x20ddb0ff, 0x302080ff]);
    assert_ne!(pixel(&fixture.pixels, 56, 88), pixel(&fixture.pixels, 24, 88));
    assert_ne!(pixel(&fixture.pixels, 56, 110), pixel(&fixture.pixels, 8, 8));
    let mut pixels = vec![0; fixture.pixels.len()];
    let mut paint = PaintRequest {
        records: words.as_ptr().cast(), records_len: len as u32,
        pages: core::ptr::null(), masks: 0, pictures: 0, base: core::ptr::null(), base_len: 0,
        pixels: pixels.as_mut_ptr(), stride: 640, width: 160, height: 140,
    };
    let mut count = 0;
    // SAFETY: words is aligned, and neither vector is resized during replay.
    unsafe {
        assert_eq!(inuit_paint(&paint, &mut count), OK);
        assert_eq!(pixels, fixture.pixels);
        pixels.fill(37);
        paint.records_len -= 64;
        assert_eq!(inuit_paint(&paint, &mut count), INVALID);
        paint.records_len += 64;
        words[table + 17] = 731;
        paint.records = words.as_ptr().cast();
        assert_eq!(inuit_paint(&paint, &mut count), inuit_abi::UNSUPPORTED);
        assert_eq!(count, 731);
        assert!(pixels.iter().all(|p| *p == 37));
        request.scratch_len = (start + len - 1) as u32;
        assert_eq!(inuit_export_scene(&request, &mut export), inuit_abi::NO_ROOM);
        assert!(export.needed > request.scratch_len);
        assert_eq!((export.records, export.used), (0, 0));
    }
}

/// Reads a page description out of the working memory.
fn read_page(bytes: &[u8]) -> PageExport {
    let word = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
    PageExport { format: word(0), width: word(4), height: word(8), stride: word(12), offset: word(16), length: word(20), reserved: word(24), reserved_again: word(28) }
}

fn empty() -> SceneExport {
    SceneExport { size: 0, version: 0, code: 0, node: 0, needed: 0, width: 0, height: 0, scale: 0.0, records: 0, record_offset: 0, record_size: 0, masks: 0, pictures: 0, page_offset: 0, page_size: 0, used: 0, warnings: 0 }
}

/// A scene a caller made: a clipped rounded rectangle with a border, a glyph
/// and a picture. Nothing in it comes from a screen.
struct Made {
    records: [inuit_scene::DrawRecord; 3],
    bytes: Vec<u8>,
    pages: [PageExport; 2],
}

impl Made {
    fn new() -> Self {
        use inuit_scene::{op, DrawRecord};
        let record = |op: u32, color: u32, rect: [f32; 4], clip: [f32; 4], detail: [f32; 4], extra: u32, border: f32| DrawRecord { op, color, rect, clip, detail, extra, border };
        let records = [
            // A blue rounded rectangle with a red border, cut off at its middle.
            record(op::RECT, 0x3366_ccff, [10.0, 10.0, 40.0, 30.0], [10.0, 10.0, 20.0, 30.0], [6.0; 4], 0xcc33_33ff, 2.0),
            // A glyph three pixels wide and five tall: the letter I.
            record(op::BLIT, 0x2222_22ff, [60.0, 10.0, 3.0, 5.0], [60.0, 10.0, 3.0, 5.0], [0.0, 0.0, 3.0, 5.0], 0, 0.0),
            // A picture of four pixels, in an eight by eight box.
            record(op::IMAGE, 0, [70.0, 10.0, 8.0, 8.0], [70.0, 10.0, 8.0, 8.0], [0.0, 0.0, 2.0, 2.0], 0, 0.0),
        ];
        let on = |bits: [u8; 3]| bits.map(|bit| if bit == 1 { 255 } else { 0 });
        let glyph = [on([1, 1, 1]), on([0, 1, 0]), on([0, 1, 0]), on([0, 1, 0]), on([1, 1, 1])].concat();
        let mut bytes = glyph.clone();
        bytes.extend_from_slice(&[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255]);
        let pages = [
            PageExport { format: MASK, width: 3, height: 5, stride: 3, offset: 0, length: glyph.len() as u32, reserved: 0, reserved_again: 0 },
            PageExport { format: PICTURE, width: 2, height: 2, stride: 8, offset: glyph.len() as u32, length: 16, reserved: 0, reserved_again: 0 },
        ];
        Self { records, bytes, pages }
    }

    /// Paints the scene into a picture, and gives the code, how many records
    /// were painted, and the pixels.
    fn paint(&self, pixels: &mut [u8]) -> (u32, u32) {
        let mut count = 0;
        let request = PaintRequest {
            records: self.records.as_ptr() as *const u8,
            records_len: (self.records.len() * 64) as u32,
            pages: self.pages.as_ptr(),
            masks: 1,
            pictures: 1,
            base: self.bytes.as_ptr(),
            base_len: self.bytes.len() as u32,
            pixels: pixels.as_mut_ptr(),
            stride: 80 * 4,
            width: 80,
            height: 40,
        };
        // SAFETY: every buffer is alive and as long as its length says.
        (unsafe { inuit_paint(&request, &mut count) }, count)
    }
}

#[test]
fn a_list_a_caller_made_is_painted_without_a_screen() {
    let made = Made::new();
    let mut pixels = vec![0u8; 80 * 40 * 4];
    assert_eq!(made.paint(&mut pixels), (OK, 3));
    let pixel = |x: usize, y: usize| {
        let at = (y * 80 + x) * 4;
        [pixels[at], pixels[at + 1], pixels[at + 2]]
    };
    assert_eq!(pixel(10, 24), [0x33, 0x33, 0xcc], "the border on the left of the rectangle");
    assert_eq!(pixel(12, 24), [0xcc, 0x66, 0x33], "the fill inside the border");
    assert_eq!(pixel(29, 24), [0xcc, 0x66, 0x33], "the last pixel the clip leaves");
    assert_eq!(pixel(30, 24), [0x00, 0x00, 0x00], "nothing is drawn after the clip");
    assert_eq!(pixel(10, 10), [0x00, 0x00, 0x00], "the corner outside the rounding");

    // The letter I: its top bar, its stem, and the space beside the stem.
    assert_eq!(pixel(60, 10), [0x22, 0x22, 0x22], "the top left of the glyph is set");
    assert_eq!(pixel(61, 12), [0x22, 0x22, 0x22], "the stem of the glyph is set");
    assert_eq!(pixel(60, 12), [0x00, 0x00, 0x00], "the space beside the stem is clear");

    // The picture's four pixels, each in a corner of its box.
    assert_eq!(pixel(72, 12), [0x00, 0x00, 0xff], "the top left of the picture is red");
    assert_eq!(pixel(77, 12), [0x00, 0xff, 0x00], "the top right of the picture is green");
    assert_eq!(pixel(72, 17), [0xff, 0x00, 0x00], "the bottom left of the picture is blue");
    assert_eq!(pixel(77, 17), [0xff, 0xff, 0xff], "the bottom right of the picture is white");
}

#[test]
fn a_page_outside_its_memory_or_of_another_format_is_refused() {
    let made = Made::new();
    let mut pixels = vec![0u8; 80 * 40 * 4];
    let mut request = PaintRequest {
        records: made.records.as_ptr() as *const u8,
        records_len: 3 * 64,
        pages: made.pages.as_ptr(),
        masks: 1,
        pictures: 1,
        base: made.bytes.as_ptr(),
        base_len: made.bytes.len() as u32,
        pixels: pixels.as_mut_ptr(),
        stride: 80 * 4,
        width: 80,
        height: 40,
    };
    let mut count = 0;
    // SAFETY: the buffers are alive; each change below is what is being tested.
    unsafe {
        // A base too short for the picture's page.
        request.base_len = 20;
        assert_eq!(inuit_paint(&request, &mut count), INVALID);
        // No pixels.
        request.base_len = made.bytes.len() as u32;
        request.pixels = std::ptr::null_mut();
        assert_eq!(inuit_paint(&request, &mut count), INVALID);
        // A stride too short for a row.
        request.pixels = pixels.as_mut_ptr();
        request.stride = 79 * 4;
        assert_eq!(inuit_paint(&request, &mut count), INVALID);
        // A record length that is not a whole number of records.
        request.stride = 80 * 4;
        request.records_len = 100;
        assert_eq!(inuit_paint(&request, &mut count), INVALID);
    }
}

#[test]
fn a_null_pointer_is_refused_by_the_export() {
    let mut fixture = Fixture::new(512 * 1024);
    let mut request = fixture.request();
    request.view_ir = std::ptr::null();
    let mut export = empty();
    // SAFETY: the null pointer is what is being tested, and the function must
    // refuse it before it follows any.
    assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, INVALID);
    assert_eq!((export.code, export.version), (INVALID, SCENE_VERSION));
    // SAFETY: a null pointer is what is being tested.
    assert_eq!(unsafe { inuit_export_scene(std::ptr::null(), &mut export) }, INVALID);
}

#[test]
fn inherited_clips_constrain_the_blur_result_not_its_input() {
    let ir = br##"{"version":7,"root":[
        {"kind":"scroll","axis":"row","style":{"id":"strip","marginLeft":32,"width":64,"height":64,"cornerRadius":8},"children":[
            {"kind":"stack","axis":"column","style":{"width":32,"height":64,"classes":["blur-[1px]"],"backgroundColor":"#ff0000"}},
            {"kind":"stack","axis":"column","style":{"width":64,"height":64}}
        ]}
    ]}"##;
    let mut fixture = Fixture::new(512 * 1024);
    let context = br#"{"inuit":{"scroll":{"screen/strip":32}}}"#;
    let mut req = fixture.request();
    req.context = context.as_ptr();
    req.context_len = context.len() as u32;
    req.view_ir = ir.as_ptr();
    req.view_ir_len = ir.len() as u32;
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    // SAFETY: the fixture owns the live request buffers.
    assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
    // Three radius-one passes leave 10/27 of the red step just outside it.
    assert_eq!(pixel(&fixture.pixels, 32, 32), [161, 161, 255, 255]);
    assert_eq!(pixel(&fixture.pixels, 31, 32), [255; 4]);
    assert_eq!(pixel(&fixture.pixels, 32, 0), [255; 4]);
}

#[test]
fn padded_pages_skip_padding_in_both_formats() {
    let mut made = Made::new();
    let mut pixels = vec![0; 80 * 40 * 4];
    made.pages[0].width = 1;
    made.pages[0].height = 2;
    made.pages[0].stride = 2;
    made.bytes[..4].copy_from_slice(&[0, 0, 255, 0]);
    made.pages[1].width = 1;
    assert_eq!(made.paint(&mut pixels), (OK, 3));
    let at = |x: usize, y: usize| &pixels[(80 * y + x) * 4..][..3];
    assert_eq!(at(60, 11), &[34; 3]);
    assert_eq!(at(72, 17), &[255, 0, 0]);
}

#[test]
fn invalid_pages_are_refused_before_even_the_first_fill() {
    for case in 0..6 {
        let mut made = Made::new();
        match case {
            0 => made.records[1].extra = 1,
            1 => made.records[2].extra = 1,
            2 => made.pages[0].format = PICTURE,
            3 => made.pages[1].format = MASK,
            4 => made.pages[0].stride = 2,
            _ => made.pages[1].stride = 7,
        }
        let mut pixels = vec![71; 80 * 40 * 4];
        assert_eq!(made.paint(&mut pixels).0, INVALID, "case {case}");
        assert!(pixels.iter().all(|&b| b == 71));
    }
}

#[test]
fn reserved_parameter_words_are_checked_before_replay() {
    use inuit_scene::DrawRecord;
    for mut slot in [
        DrawRecord::linear_gradient([0., 0., 1., 1.], 0, 1),
        DrawRecord::radial_gradient([0., 0.], 1., 0, 1),
        DrawRecord::shadow([0., 0.], 1., 1),
    ] {
        for word in [2, 3] {
            slot.clip[word] = f32::from_bits(1);
            let mut made = Made::new();
            made.records[2] = slot;
            let mut pixels = vec![71; 80 * 40 * 4];
            assert_eq!(made.paint(&mut pixels).0, INVALID);
            assert!(pixels.iter().all(|&b| b == 71));
            slot.clip[word] = 0.;
        }
    }
}

#[test]
fn invalid_dimensions_and_stride_set_the_report_code() {
    let mut fixture = Fixture::new(512 * 1024);
    for (width, stride) in [(0., 640), (160., 639)] {
        let mut request = fixture.request();
        request.width = width;
        request.stride = stride;
        let mut report = RenderReport { code: OK, node: 0, needed: 0, records: 0, warnings: 0 };
        // SAFETY: these invalid dimensions only reduce the buffers required.
        assert_eq!(unsafe { inuit_render(&request, &mut report) }, INVALID);
        assert_eq!(report.code, INVALID);
    }
}
