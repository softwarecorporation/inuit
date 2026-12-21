use inuit_abi::*;

const SCREEN: &str = include_str!("../../../examples/controls/controls.v7.json");
const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const CONTEXT: &[u8] = br#"{"query":"files","inuit":{"pressPath":"screen/row/open"}}"#;

fn request(ir: &str, scratch: &mut [u8]) -> RenderRequest {
    RenderRequest {
        view_ir: ir.as_ptr(),
        view_ir_len: ir.len() as u32,
        context: CONTEXT.as_ptr(),
        context_len: CONTEXT.len() as u32,
        width: 320.0,
        height: 200.0,
        scale: 2.0,
        font: FONT.as_ptr(),
        font_len: FONT.len() as u32,
        font_index: 0,
        scratch: scratch.as_mut_ptr(),
        scratch_len: scratch.len() as u32,
        pixels: core::ptr::null_mut(),
        stride: 0,
    }
}

fn read(req: &RenderRequest, focused: u32) -> [ControlRecord; 3] {
    let mut out = ControlExport::default();
    // SAFETY: the fixture owns all buffers for this call and the read below.
    assert_eq!(unsafe { inuit_controls(req, &mut out, focused) }, OK);
    assert_eq!(out.records, 3);
    assert_eq!(out.record_offset + 3 * 64, out.text_offset);
    assert_eq!(out.text_offset + out.text_len, out.used);
    assert!(out.used <= req.scratch_len);
    unsafe {
        req.scratch
            .add(out.record_offset as usize)
            .cast::<[ControlRecord; 3]>()
            .read_unaligned()
    }
}

fn step(req: &RenderRequest, current: u32, direction: u32, scope: u32) -> u32 {
    let mut out = FocusReport::default();
    // SAFETY: each caller keeps the fixture and its scratch alive.
    assert_eq!(
        unsafe { inuit_focus_next(req, &mut out, current, direction, scope) },
        OK
    );
    assert_eq!(out.handled, (out.id != 0) as u32);
    out.id
}

#[test]
fn moving_the_second_row_preserves_identity_and_document_order() {
    let mut scratch = vec![0; 128 * 1024];
    let req = request(SCREEN, &mut scratch);
    let [open, locked, search] = read(&req, 0);
    assert_eq!((open.flags, locked.flags, search.flags), (12, 10, 8));
    assert_eq!(locked.action_len, 0);
    assert_eq!(step(&req, 0, 0, 0), open.id);
    assert_eq!(step(&req, open.id, 0, 0), search.id);
    assert_eq!(step(&req, search.id, 1, 0), open.id);
    assert_eq!(step(&req, open.id, 0, 1), 0);
    assert_eq!(step(&req, search.id, 0, 0), 0);
    assert_eq!(step(&req, open.id, 1, 0), 0);
    let moved = SCREEN.replace("\"height\":40", "\"height\":60");
    let req = request(&moved, &mut scratch);
    let after = read(&req, search.id)[2];
    assert_eq!(
        (after.id, after.flags, after.y - search.y),
        (search.id, 9, 40.0)
    );
}

#[test]
fn ancestor_and_viewport_clips_limit_geometry_and_traversal() {
    let mut scratch = vec![0; 128 * 1024];
    let clipped = SCREEN.replace("\"width\":200", "\"width\":70");
    let mut req = request(&clipped, &mut scratch);
    req.height = 40.0;
    let [open, locked, search] = read(&req, 0);
    assert_eq!(open.w, 140.0);
    assert_eq!((locked.flags, search.flags, search.h), (2, 0, 0.0));
    assert_eq!(step(&req, 0, 1, 0), open.id);
    assert_eq!(step(&req, open.id, 0, 0), 0);
}

#[test]
fn reports_short_scratch_and_invalid_arguments() {
    let mut scratch = vec![0; 128 * 1024];
    let mut req = request(SCREEN, &mut scratch);
    let mut out = ControlExport::default();
    let mut focus = FocusReport::default();
    // SAFETY: only shorten the exclusive buffer; null is rejected before use.
    unsafe {
        assert_eq!(inuit_controls(&req, &mut out, 0), OK);
        req.scratch_len = out.used - 1;
        assert_eq!(inuit_controls(&req, &mut out, 0), NO_ROOM);
        assert_eq!(out.needed, req.scratch_len + 1);
        assert_eq!(inuit_focus_next(&req, &mut focus, 0, 2, 0), INVALID);
        assert_eq!(inuit_focus_next(&req, &mut focus, 0, 0, 999), INVALID);
        req.scratch_len = 1;
        assert_eq!(inuit_focus_next(&req, &mut focus, 0, 0, 0), NO_ROOM);
        assert!(focus.needed > 1);
        assert_eq!(inuit_controls(&req, core::ptr::null_mut(), 0), INVALID);
    }
}
