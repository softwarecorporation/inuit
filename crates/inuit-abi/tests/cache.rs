use inuit_abi::*;

const KEY: &[u8] = include_bytes!("../../../examples/keycap/keycap.v7.json");
const SELECTED: &[u8] = include_bytes!("../../../examples/keycap/selected.json");

fn font() -> Option<Vec<u8>> {
    [
        "/System/Library/Fonts/Supplemental/Arial.ttf",
        "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
        r"C:\Windows\Fonts\arial.ttf",
    ]
    .into_iter()
    .find_map(|path| std::fs::read(path).ok())
}

#[test]
fn changed_context_reuses_text_without_retaining_scratch() {
    let Some(font) = font() else { return };
    let mut scratch = vec![0; 1 << 20];
    let mut pixels = vec![0; 64 * 24 * 4];
    let mut bytes = vec![0; font.len() + 64 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut req = RenderRequest {
        view_ir: KEY.as_ptr(),
        view_ir_len: KEY.len() as u32,
        context: SELECTED.as_ptr(),
        context_len: SELECTED.len() as u32,
        font: font.as_ptr(),
        font_len: font.len() as u32,
        font_index: 0,
        width: 64.,
        height: 24.,
        scale: 1.,
        pixels: pixels.as_mut_ptr(),
        stride: 256,
        scratch: scratch.as_mut_ptr(),
        scratch_len: scratch.len() as u32,
    };
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    // SAFETY: all buffers are disjoint, initialized, and live for every call.
    let draw = |req: &RenderRequest, report: &mut RenderReport, cache: &mut RenderCache| unsafe {
        inuit_render_cached(req, report, cache)
    };
    cache.len = 8;
    assert_eq!(draw(&req, &mut report, &mut cache), NO_ROOM);
    assert!(cache.needed > 8 && report.needed == cache.needed);
    cache.len = bytes.len() as u32;
    req.scratch_len = 16;
    assert_eq!(draw(&req, &mut report, &mut cache), NO_ROOM);
    assert!(report.needed > 16 && cache.needed == 0);
    req.scratch_len = scratch.len() as u32;
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    assert_eq!(cache.rasterized, 4);
    assert!(cache.measured > 0);
    scratch.fill(0xa5);
    req.scratch_len = 1;
    let records = report.records;
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    assert_eq!((cache.reused, cache.repainted, report.records), (1, 0, records));
    let mut changed = KEY.to_vec();
    changed[0] = b'!';
    req.view_ir = changed.as_ptr();
    assert_ne!(draw(&req, &mut report, &mut cache), OK);
    assert_eq!(cache.reused, 0);
    req.view_ir = KEY.as_ptr();
    req.scratch_len = scratch.len() as u32;
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    assert_eq!((cache.reused, cache.measured, cache.rasterized), (0, 0, 0));
    let other = br#"{"selected":false,"title":"Ctrl"}"#;
    req.context = other.as_ptr();
    req.context_len = other.len() as u32;
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    assert_eq!((cache.rasterized, cache.measured), (0, 0));
    let mut expected = vec![0; pixels.len()];
    req.pixels = expected.as_mut_ptr();
    assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
    assert!(pixels == expected);

    for title in ["C", "Ctr", "Z", "Zl", "", "Ctrl"] {
        let context = format!(r#"{{"selected":false,"title":"{title}"}}"#);
        req.context = context.as_ptr();
        req.context_len = context.len() as u32;
        req.pixels = pixels.as_mut_ptr();
        assert_eq!(draw(&req, &mut report, &mut cache), OK);
        assert_eq!(cache.reused, 0);
        assert_eq!(cache.rasterized, u32::from(title == "Z"));
        assert!((1..64 * 24).contains(&cache.repainted), "{title}: {}", cache.repainted);
        expected.fill(0);
        req.pixels = expected.as_mut_ptr();
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        assert!(pixels == expected, "{title}");
    }
    req.pixels = pixels.as_mut_ptr();
    req.context = SELECTED.as_ptr();
    req.context_len = SELECTED.len() as u32;
    req.width = 32.;
    req.height = 12.;
    req.scale = 2.;
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    assert!(cache.rasterized > 0 && cache.repainted == 64 * 24);
    req.font_index = u32::MAX;
    assert_eq!(draw(&req, &mut report, &mut cache), BAD_FONT);
    req.font_index = 0;
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    let broken = vec![0; font.len()];
    req.font = broken.as_ptr();
    assert_eq!(draw(&req, &mut report, &mut cache), BAD_FONT);
    req.font = font.as_ptr();
    cache.font_revision = 1;
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    assert_eq!(cache.reused, 1);
    cache.font_revision = 2;
    assert_eq!(draw(&req, &mut report, &mut cache), OK);
    assert_eq!(cache.reused, 0);
}
