use inuit_abi::*;

const KEY: &[u8] = include_bytes!("../../../examples/keycap/keycap.v7.json");
const SELECTED: &[u8] = include_bytes!("../../../examples/keycap/selected.json");

#[test]
fn cold_cache_reuses_scratch_between_glyphs() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let ir = br#"{"version":7,"root":[{"kind":"text","style":{"fontSize":32},
        "content":"The quick brown fox jumps over the lazy dog. 0123456789"}]}"#;
    let mut scratch = vec![0; 1 << 20];
    let mut bytes = vec![0; font.len() + 256 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut pixels = vec![0; 960 * 64 * 4];
    let mut expected = vec![0; pixels.len()];
    let mut req = RenderRequest {
        view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: core::ptr::null(), context_len: 0,
        font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
        width: 960., height: 64., scale: 1., pixels: expected.as_mut_ptr(), stride: 960 * 4,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
    };
    let mut report = RenderReport::default();
    // SAFETY: the buffers are live and disjoint, and both scratch lengths fit.
    assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
    req.pixels = pixels.as_mut_ptr();
    scratch.fill(0xa5);
    req.scratch_len = 32 * 1024;
    assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
    assert_eq!(cache.rasterized, 38); // Lowercase alphabet, capital T, period and digits.
    assert!(pixels == expected);
}

#[test]
fn mixed_rows_redraw_a_long_selection_in_frame_scratch() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":144,"height":120,"fontSize":16,"lineHeight":21,"padding":2.5}}]}"#;
    let text = format!("aאב{}", "aב".repeat(103));
    let mut bytes = vec![0; 256 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, font_revision: 1, ..Default::default() };
    let mut scratch = vec![0; 1 << 20];
    let mut pixels = vec![0; 160 * 128 * 4];
    let mut expected = vec![0; pixels.len()];
    let end = text.len();
    let selections = [(0, 1, [0, 1]), (end, 0, [1, end]), (end, 0, [1, end]),
        (end, 1, [0, end]), (0, 1, [0, 1])];
    let frames = selections.into_iter().map(|(anchor, caret, marked)| {
        (48, serde_json::json!({"s": text, "inuit": {"fields": {"#0": {
            "anchor": anchor, "caret": caret, "marked": marked
        }}}}))
    });
    // Replacing the marked text needs a new glyph mask. More room for
    // records must not take away the workspace for that mask.
    let replacement = format!("zגא{}", "zג".repeat(103));
    // Each list fits the retained records, but both cannot fit together.
    let long = format!("aאב{}", "aב".repeat(190));
    let bare = serde_json::json!({"s": long});
    let marked = serde_json::json!({"s": long, "inuit": {"fields": {"#0": {
        "anchor": long.len(), "caret": 0, "marked": [1, long.len()]
    }}}});
    for (kib, context) in frames.chain([
        (32, serde_json::json!({"s": text})),
        (38, serde_json::json!({"s": replacement})),
        (64, bare.clone()), (64, marked.clone()), (0, marked), (64, bare),
    ]) {
        let data = context.to_string();
        let mut req = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: data.as_ptr(), context_len: data.len() as u32,
            font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
            width: 160., height: 128., scale: 1., pixels: expected.as_mut_ptr(), stride: 640,
            scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
        };
        let mut report = RenderReport::default();
        // SAFETY: disjoint live buffers; only the cache and target persist between frames.
        expected.fill(0);
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        req.pixels = pixels.as_mut_ptr();
        req.scratch_len = kib * 1024;
        scratch.fill(0xa5);
        assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
        assert!(pixels == expected);
    }
}

#[test]
fn scaled_highlights_survive_an_oversized_frame_and_retry() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let ir = br#"{"version":7,"root":[{"kind":"stack","axis":"row","style":{"scaleX":0.875},"children":[
        {"kind":"input","bind":"s","multiline":true,"style":{"width":144,"height":120,
        "fontSize":16,"lineHeight":21,"padding":2.5}}]}]}"#;
    let text = format!("aאב{}", "aב".repeat(103));
    let end = text.len();
    let mut bytes = vec![0; 256 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, font_revision: 1, ..Default::default() };
    let mut scratch = vec![0; 1 << 20];
    let mut pixels = vec![0; 160 * 128 * 4];
    let mut expected = pixels.clone();
    for (anchor, caret, marked) in [(0, 1, [0, 1]), (end, 0, [1, end]), (end, 1, [0, end]), (0, 1, [0, 1])] {
        let data = serde_json::json!({"s": text, "inuit": {"fields": {"#0": {
            "anchor": anchor, "caret": caret, "marked": marked
        }}}}).to_string();
        expected.fill(0);
        let mut req = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: data.as_ptr(), context_len: data.len() as u32,
            font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
            width: 160., height: 128., scale: 1., pixels: expected.as_mut_ptr(), stride: 640,
            scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
        };
        let mut report = RenderReport::default();
        // SAFETY: all buffers are disjoint and live across each call.
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        let records = report.records;
        req.pixels = pixels.as_mut_ptr();
        if marked == [0, end] {
            let prior = pixels.clone();
            req.scratch_len = 256;
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, NO_ROOM);
            assert!(report.needed > req.scratch_len && cache.needed == 0 && pixels == prior);
        }
        for kib in [48, 0] {
            req.scratch_len = kib * 1024;
            scratch.fill(0xa5);
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
            assert_eq!((report.records, cache.reused), (records, u32::from(kib == 0)));
            assert!(pixels == expected);
        }
    }
}

#[test]
fn growing_the_cache_never_loses_a_frame_at_a_partition_boundary() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let ir = br#"{"root":[{"content":"AAAA","kind":"text"}],"version":7}"#;
    let mut scratch = vec![0; 64 * 1024];
    let mut pixels = vec![0; 300 * 100 * 4];
    let req = RenderRequest {
        view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: core::ptr::null(), context_len: 0,
        font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
        width: 300., height: 100., scale: 1., pixels: pixels.as_mut_ptr(), stride: 1200,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
    };
    let mut bytes = vec![0; 16384];
    let mut first = None;
    for len in (4096..=bytes.len()).step_by(8) {
        bytes[..len].fill(0);
        let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: len as u32, font_revision: 1, ..Default::default() };
        // SAFETY: every attempt starts with fresh cache memory and disjoint live buffers.
        let code = unsafe { inuit_render_cached(&req, &mut RenderReport::default(), &mut cache) };
        if code == OK {
            if len >= *first.get_or_insert(len) + 512 { return; }
        } else {
            assert_eq!(code, NO_ROOM);
            assert!(first.is_none(), "{first:?} bytes worked but {len} failed");
            assert!(cache.needed > cache.len);
        }
    }
    panic!("no complete block fit");
}

#[test]
fn guest_ligatures_match_shaped_ink_across_edits() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    // Geist joins ff, Instrument joins ffi and ffl but has no ff pair.
    check_ligatures(font, [3, 2, 2, 5, 1]);
    check_ligatures(include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf"), [3, 1, 1, 4, 2]);
    // Leave the presentation forms in cmap, but hide the substitution table.
    let mut control = font.to_vec();
    let gsub = control[12..].chunks_exact_mut(16).find(|entry| &entry[..4] == b"GSUB").unwrap();
    gsub[..4].copy_from_slice(b"NONE");
    check_ligatures(&control, [4, 3, 3, 6, 2]);
}

fn check_ligatures(font: &[u8], counts: [usize; 5]) {
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 1 << 20];
    let mut bytes = vec![0; font.len() + 256 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut retained = vec![0; 300 * 100 * 4];
    let mut direct = vec![0; retained.len()];
    let mut compare = |ir: &str, data: &str| {
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 300., 100., 1.).unwrap();
        let expected = inuit::software(&frame);
        let mut req = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
            context: data.as_ptr(), context_len: data.len() as u32,
            font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
            width: 300., height: 100., scale: 1., pixels: direct.as_mut_ptr(), stride: 1200,
            scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
        };
        let mut report = RenderReport::default();
        // SAFETY: the buffers are disjoint and the cache and pixels survive every edit.
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        req.pixels = retained.as_mut_ptr();
        scratch.fill(0xa5);
        assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
        for (mode, pixels) in [("fresh", &direct), ("cached", &retained)] {
            let diff = pixels.chunks_exact(4).zip(expected.chunks_exact(4)).filter(|(a, b)| a != b).count();
            assert_eq!(diff, 0, "{mode} {counts:?} {ir} {data}");
        }
    };
    for (left, right) in [(3.5, 11.), (11., 3.5)] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"stack","axis":"column","alignItems":"stretch",
            "style":{"height":100,"width":300},"children":[
                {"kind":"text","content":"One two three four five six seven eight nine",
                 "style":{"backgroundColor":"#1188cc","flexShrink":1,"height":90,"marginLeft":left,"marginRight":right}},
                {"kind":"stack","axis":"row","style":{"backgroundColor":"#eebb99","flexShrink":1,"height":60}}]}]});
        compare(&ir.to_string(), "{}");
    }
    let inline = r##"{"version":7,"root":[{"kind":"text","parts":[{"kind":"expr","value":"a"},
        {"kind":"expr","value":"b","style":{"foregroundColor":"#ff0000"}}]}]}"##;
    for data in [r#"{"a":"fi","b":"ve"}"#, r#"{"a":"f","b":"ive"}"#, r#"{"a":"fi","b":"ve"}"#,
        r#"{"a":"litt","b":"le"}"#, r#"{"a":"lit","b":"tle"}"#, r#"{"a":"litt","b":"le"}"#,
        r#"{"a":"A","b":"VA"}"#, r#"{"a":"AV","b":"A"}"#, r#"{"a":"A","b":"VA"}"#,
        r#"{"a":"ff","b":"i"}"#, r#"{"a":"f","b":"fi"}"#, r#"{"a":"ffi","b":"ce"}"#,
        r#"{"a":"ff","b":"er"}"#, r#"{"a":"f","b":"fer"}"#, r#"{"a":"ff","b":"er"}"#,
        r#"{"a":"f\u200cfi","b":"ce"}"#,
        r#"{"a":"fi\u200cf","b":"ive"}"#, r#"{"a":"fi\u200cfi","b":"ve"}"#,
        r#"{"a":"f","b":"i\u200cfi"}"#, r#"{"a":"f\u200cif","b":"ive"}"#] {
        compare(inline, data);
    }
    for spacing in [0, 2] {
        let links = serde_json::json!({"version":7,"root":[{"kind":"text",
            "style":{"width":51.5,"fontSize":16,"lineHeight":20,"letterSpacing":spacing},"parts":[
            {"kind":"expr","value":"a","link":"one","onClick":"/one"},
            {"kind":"expr","value":"b","link":"two","onClick":"/two","style":{"foregroundColor":"#ff0000"}}]}]}).to_string();
        // At spacing 2, tee wraps in Geist. Its natural row exceeds 20px.
        for text in ["אב ffi", "אב ffl", "אב tee"] {
            for at in [5, 6, 7, 5] {
                let (a, b) = text.split_at(at);
                compare(&links, &serde_json::json!({"a":a,"b":b}).to_string());
            }
        }
    }
    let clamped = inline.replace(r#""parts":"#, r#""style":{"width":50,"lineClamp":1},"parts":"#);
    for data in [r#"{"a":"f","b":"ive five five"}"#, r#"{"a":"fi","b":"ve five five"}"#] {
        compare(&clamped, data);
    }
    let field = r#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"width":200,"height":36,"fontSize":24,"letterSpacing":2}}]}"#;
    for (s, caret, anchor) in [("five", 0, 1), ("five", 1, 2), ("five", 2, 0), ("fve", 1, 1), ("five", 1, 1), ("fly", 2, 1),
        ("AV", 2, 2), ("AV ", 3, 1), ("AV  ", 3, 4)] {
        compare(field, &serde_json::json!({"s":s,"inuit":{"fields":{"#0":{"caret":caret,"anchor":anchor}}}}).to_string());
    }
    let face = inuit_text::Face::new(font, 0, 400).unwrap();
    for s in ["ffi", "office", "ofice", "ff", "ffl", "five", "tt", "little"] {
        compare(field, &serde_json::json!({"s":s}).to_string());
        for (caret, anchor) in [(1, 1), (1, 2), (2, 1), (s.len(), 0)] {
            compare(field, &serde_json::json!({"s":s,"inuit":{"fields":{"#0":{"caret":caret,"anchor":anchor}}}}).to_string());
        }
    }
    for (s, count) in ["five", "ffi", "ffl", "office", "ff"].into_iter().zip(counts) {
        let mem = &mut inuit_core::scratch::Scratch::new(&mut scratch);
        let data = serde_json::json!({"s":s}).to_string();
        let screen = inuit_core::read_view_ir(field.as_bytes(), Some(data.as_bytes()), 1., mem).unwrap();
        let laid = inuit_layout::layout(&screen, 300., 100., &mut inuit_text::SingleFace(&face), mem).unwrap();
        let text = laid.nodes[1].text.unwrap();
        let runs = inuit_text::shape(&face, &[], s, 24.);
        assert_eq!(text.glyphs.len(), count, "{s}");
        assert!(text.glyphs.iter().map(|g| g.glyph).eq(runs.glyphs.iter().map(|g| g.id)), "{s}");
        let cells = laid.nodes[1].cells();
        for stop in inuit_text::shaping::stops_spaced(s, &runs, 2.) {
            assert_eq!(inuit_layout::field_hit(s, cells, text.height, stop.x, 0.), stop.byte);
            assert!((inuit_layout::field_position(s, cells, text.height, stop.byte).0 - stop.x).abs() < 0.001);
        }
    }
    for s in ["  AV fi  fl\t", "fi\t\tAV  fi", "office fly"] {
        let data = serde_json::json!({"s":s}).to_string();
        let mem = &mut inuit_core::scratch::Scratch::new(&mut scratch);
        let screen = inuit_core::read_view_ir(field.as_bytes(), Some(data.as_bytes()), 1., mem).unwrap();
        let laid = inuit_layout::layout(&screen, 300., 100., &mut inuit_text::SingleFace(&face), mem).unwrap();
        let text = laid.nodes[1].text.unwrap();
        let cells = laid.nodes[1].cells();
        let replay = inuit_text::plain_cells(&face, s, &screen.nodes[1].style, f32::INFINITY, mem).unwrap();
        assert_eq!(cells, replay, "{s:?}");
        for byte in 0..=s.len() {
            let (x, y) = inuit_layout::field_position(s, cells, text.height, byte);
            assert_eq!(inuit_layout::field_hit(s, cells, text.height, x, y), byte, "{s:?}");
        }
    }
}

#[test]
fn guest_recolors_adjacent_expr_parts_when_only_the_boundary_moves() {
    let original = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = inuit_text::Face::new(original, 0, 400).unwrap();
    assert_ne!(face.glyph('\u{301}'), 0);
    check_inline_colours(original);
    // Keep Latin-1 glyphs but omit combining marks, as in Space's subset.
    let mut font = original.to_vec();
    let cmap = original[12..].chunks_exact(16).find(|entry| &entry[..4] == b"cmap").unwrap();
    let offset = u32::from_be_bytes(cmap[8..12].try_into().unwrap()) as usize;
    let header = [0, 1, 3, 1, 0, 12, 6, 522, 0, 0, 256];
    for (out, value) in font[offset..].chunks_exact_mut(2).zip(header.into_iter().chain((0..=255u8).map(|c| face.glyph(c.into())))) {
        out.copy_from_slice(&value.to_be_bytes());
    }
    check_inline_colours(&font);
}

fn check_inline_colours(font: &[u8]) {
    let runs = br##"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"width":80,"height":32,"backgroundColor":"#000000"},"children":[{"kind":"text","style":{"fontSize":16,"foregroundColor":"#ffffff"},"parts":[{"kind":"expr","value":"a"},{"kind":"expr","value":"b","style":{"fontWeight":700,"foregroundColor":"#ff0000"}}]}]}]}"##;
    let plain = r##"{"version":7,"root":[{"kind":"stack","axis":"column","style":{"width":80,"height":32,"backgroundColor":"#000000"},"children":[{"kind":"text","content":"A é B","style":{"fontSize":16,"foregroundColor":"#ffffff"}}]}]}"##.as_bytes();
    let contexts = [
        (r#"{"a":"A ","b":"é B"}"#.as_bytes(), 1),
        (r#"{"a":"A é ","b":"B"}"#.as_bytes(), 2),
        (r#"{"a":"A ","b":"é B"}"#.as_bytes(), 1),
        (br#"{"a":"A \u200f","b":"\u00e9 B"}"#.as_slice(), 1),
        (br#"{"a":"A \u200f\u00e9 ","b":"B"}"#.as_slice(), 2),
        (br#"{"a":"A \u200f","b":"\u00e9 B"}"#.as_slice(), 1),
        (br#"{"a":"A e\u0301 ","b":"B"}"#.as_slice(), 2),
        (br#"{"a":"A ","b":"e\u0301 B"}"#.as_slice(), 1),
        (br#"{"a":"A e","b":"\u0301 B"}"#.as_slice(), 2),
        (br#"{"a":"A e\u0301 ","b":"B"}"#.as_slice(), 2),
    ];
    let context = contexts[0].0;
    let mut scratch = vec![0; 1 << 20];
    let mut bytes = vec![0; font.len() + 64 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut pixels = vec![0; 80 * 32 * 4];
    let mut expected = vec![0; pixels.len()];
    let mut req = RenderRequest {
        view_ir: plain.as_ptr(), view_ir_len: plain.len() as u32,
        context: context.as_ptr(), context_len: context.len() as u32,
        font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
        width: 80., height: 32., scale: 1., pixels: expected.as_mut_ptr(), stride: 320,
        scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
    };
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    // SAFETY: the buffers above stay live and disjoint throughout all calls.
    assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
    assert!(report.records >= 4 && expected.iter().any(|p| *p != 0));
    let parent = expected.clone();
    let columns: Vec<_> = (0..80).filter(|&x| (0..32).any(|y| parent[(y * 80 + x) * 4 + 2] > 0)).collect();
    let mut glyphs = Vec::new();
    for x in columns {
        if glyphs.last().is_none_or(|&(_, end)| end != x) {
            glyphs.push((x, x + 1));
        } else {
            glyphs.last_mut().unwrap().1 = x + 1;
        }
    }
    assert_eq!(glyphs.len(), 3, "separate ink columns for A, é and B");
    req.view_ir = runs.as_ptr();
    req.view_ir_len = runs.len() as u32;
    for (context, first_red) in contexts {
        req.context = context.as_ptr();
        req.context_len = context.len() as u32;
        req.pixels = pixels.as_mut_ptr();
        scratch.fill(0xa5);
        assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
        assert_eq!(report.warnings, 0);
        req.pixels = expected.as_mut_ptr();
        expected.fill(0);
        scratch.fill(0x5a);
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        assert!(pixels == expected, "cached and uncached boundary {first_red}");
        // Hold size constant to isolate colour at each moving boundary.
        for (i, (actual, white)) in pixels.chunks_exact(4).zip(parent.chunks_exact(4)).enumerate() {
            let red = i % 80 >= glyphs[first_red].0;
            let wanted = if red { [0, 0, white[2], white[3]] } else { [white[0], white[1], white[2], white[3]] };
            assert_eq!(actual, wanted, "BGRA at ({}, {}), boundary {first_red}", i % 80, i / 80);
        }
    }
}

#[test]
fn inline_focus_wraps_moves_and_clears_without_remeasuring() {
    let ir = r##"{"version":7,"root":[{"kind":"text","style":{"id":"route","fontSize":18,"lineHeight":28},"parts":[
        {"kind":"literal","value":"Café "},
        {"kind":"literal","value":"guide to night trains across the Alps","link":"guide","onClick":"/guide","style":{"foregroundColor":"#ff0000"}},
        {"kind":"literal","value":". "},
        {"kind":"literal","value":"East","link":"east","onClick":"/east","style":{"foregroundColor":"#00ff00"}},
        {"kind":"literal","value":"West","link":"west","onClick":"/west","style":{"foregroundColor":"#0000ff"}}
    ]}]}"##;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut scratch = vec![0; 1 << 20];
    let mut bytes = vec![0; font.len() + 128 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut pixels = vec![0; 220 * 144 * 4];
    let mut fresh = vec![0; pixels.len()];
    let mut plain = Vec::new();
    let mut east_end = 0;
    let mut report = RenderReport::default();
    for key in ["none", "guide", "east", "west", "none"] {
        let context = if key == "none" { "{}".to_owned() } else {
            serde_json::json!({"inuit":{"focus":{(format!("screen/route/{key}")): {}}}}).to_string()
        };
        let mut req = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
            context: context.as_ptr(), context_len: context.len() as u32,
            font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
            width: 220., height: 144., scale: 1., pixels: pixels.as_mut_ptr(), stride: 220 * 4,
            scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
        };
        // SAFETY: the buffers stay alive and disjoint for both calls.
        scratch.fill(0xa5);
        assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
        if plain.is_empty() { plain = pixels.clone(); }
        else { assert_eq!((cache.measured, cache.rasterized), (0, 0)); }
        let records = report.records;
        req.pixels = fresh.as_mut_ptr();
        fresh.fill(0);
        scratch.fill(0x5a);
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        assert_eq!(records, report.records, "{key}");
        assert!(pixels == fresh, "cached focus differs from fresh: {key}");
        let mut rows = Vec::new();
        for (i, (a, b)) in pixels.chunks_exact(4).zip(plain.chunks_exact(4)).enumerate() {
            if a == b { continue; }
            let ink = match key {
                "guide" => [0, 0, 255], "east" => [0, 255, 0], "west" => [255, 0, 0],
                _ => panic!("focus left stale pixels"),
            };
            assert_eq!(a[..3], ink);
            let (x, y) = (i % 220, i / 220);
            if key == "east" { east_end = east_end.max(x + 1); }
            if key == "west" && rows.is_empty() { assert_eq!(x, east_end); }
            if rows.last() != Some(&y) { rows.push(y); }
        }
        match key {
            "guide" => assert_eq!(rows, [26, 27, 54, 55]),
            "east" | "west" => assert_eq!(rows, [54, 55]),
            _ => assert!(rows.is_empty()),
        }
    }
}

#[test]
fn changed_context_reuses_text_without_retaining_scratch() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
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
    // The suffix matches and the replacement needs no JSON escapes, but it
    // splits a UTF-8 sequence. A miss must not replace the last good pixels.
    let invalid = b"{\"selected\":false,\"title\":\"C\xc3\"}";
    req.context = invalid.as_ptr();
    req.context_len = invalid.len() as u32;
    assert_eq!(draw(&req, &mut report, &mut cache), BAD_DOCUMENT);
    assert_eq!(pixels, expected);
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

const ROWS: &[u8] = br##"{"version":7,"root":[{
    "kind":"stack","axis":"column","alignItems":"start",
    "style":{"width":32,"height":32,"padding":4,"backgroundColor":"#ffffff"},
    "children":[
        {"kind":"if","condition":"tall",
         "thenChildren":[{"kind":"stack","axis":"row","style":{"width":16,"height":12,"backgroundColor":"#ff0000"}}],
         "elseChildren":[{"kind":"stack","axis":"row","style":{"width":16,"height":6,"backgroundColor":"#ff0000"}}]},
        {"kind":"if","condition":"middle",
         "thenChildren":[{"kind":"stack","axis":"row","style":{"width":16,"height":6,"backgroundColor":"#00ff00"}}]},
        {"kind":"stack","axis":"row","style":{"width":16,"height":6,"backgroundColor":"#0000ff"}}
    ]
}]}"##;

const BEFORE: &[u8] = br#"{"middle":true}"#;

fn check_rows(ir: &[u8], contexts: &[&[u8]], sentinels: bool) -> Vec<u64> {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut scratch = vec![0; 1 << 20];
    let mut bytes = vec![0; font.len() + 64 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut pixels = vec![0; 32 * 32 * 4];
    let mut expected = vec![0; pixels.len()];
    let mut report = RenderReport { code: 0, node: 0, needed: 0, records: 0, warnings: 0 };
    let mut areas = Vec::new();
    for (i, &context) in contexts.iter().enumerate() {
        scratch.fill(0xa5);
        let mut req = RenderRequest {
            view_ir: ir.as_ptr(),
            view_ir_len: ir.len() as u32,
            context: context.as_ptr(),
            context_len: context.len() as u32,
            font: font.as_ptr(),
            font_len: font.len() as u32,
            font_index: 0,
            width: 32.,
            height: 32.,
            scale: 1.,
            pixels: pixels.as_mut_ptr(),
            stride: 32 * 4,
            scratch: scratch.as_mut_ptr(),
            scratch_len: scratch.len() as u32,
        };
        // SAFETY: all buffers are live, initialized and disjoint for both calls.
        if i == 0 {
            cache.len = font.len() as u32 + 4096;
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, NO_ROOM);
            assert!(cache.needed > cache.len && cache.needed == report.needed);
            assert!(bytes[cache.len as usize..].iter().all(|&b| b == 0));
            bytes.fill(0);
            cache.len = bytes.len() as u32;
            scratch.fill(0xa5);
            req.scratch_len = 16;
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, NO_ROOM);
            assert!(report.needed > req.scratch_len && cache.needed == 0);
            assert!(scratch[16..].iter().all(|&b| b == 0xa5));
            assert!(pixels.iter().all(|&b| b == 0));
            req.scratch_len = scratch.len() as u32;
        }
        assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK,
            "frame {i}: cache needs {}, report needs {}", cache.needed, report.needed);
        areas.push(cache.repainted);
        let summary = (report.records, report.warnings);
        expected.fill(0);
        req.pixels = expected.as_mut_ptr();
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        assert_eq!(summary, (report.records, report.warnings));
        if sentinels {
            // Removing the middle row moves the last from y=16 to y=10.
            // The painter rounds the half-pixel rectangle margin outwards.
            let outside = if i == 0 { &mut pixels } else { &mut expected };
            for (i, pixel) in outside.chunks_exact_mut(4).enumerate() {
                if !(3..21).contains(&(i % 32)) || !(9..23).contains(&(i / 32)) {
                    pixel.fill(0xa5);
                }
            }
            if i == 0 { continue; }
            assert_eq!(cache.repainted, 18 * 14);
        }
        let different = pixels.chunks_exact(4).zip(expected.chunks_exact(4)).filter(|(a, b)| a != b).count();
        assert_eq!(different, 0, "different pixels for {}", String::from_utf8_lossy(context));
    }
    areas
}

#[test]
fn taller_first_row_moves_both_following_rows() {
    let areas = check_rows(ROWS, &[BEFORE, br#"{"middle":true,"tall":true}"#], false);
    assert_eq!(areas[1], 18 * 26);
}

#[test]
fn removing_a_row_clears_the_old_tail() {
    check_rows(ROWS, &[BEFORE, br#"{}"#], false);
}

#[test]
fn removing_a_row_leaves_pixels_outside_damage_untouched() {
    check_rows(ROWS, &[BEFORE, br#"{}"#], true);
}

#[test]
fn clearing_a_mark_after_reuse_erases_the_rotated_ink() {
    let ir = br##"{"version":7,"root":[{"kind":"input","bind":"s","style":{
        "width":30,"height":22,"padding":2,"fontSize":12,"lineHeight":16,
        "rotate":35,"backgroundColor":"#ffffff"}}]}"##;
    let plain = br#"{"s":"ab"}"#;
    let marked = br##"{"s":"ab","inuit":{"fields":{"#0":{"anchor":0,"caret":0,"marked":[0,2]}}}}"##;
    let areas = check_rows(ir, &[plain, marked, marked, plain, plain], false);
    assert_eq!((areas[2], areas[4]), (0, 0));
}

#[test]
fn growing_a_label_keeps_the_unfocused_field_out_of_damage() {
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"column","children":[
        {"kind":"text","bind":"x","style":{"width":32,"height":8,"fontSize":3}},
        {"kind":"input","bind":"s","multiline":true,"style":{"width":32,"height":14,"fontSize":4}},
        {"kind":"stack","axis":"row","style":{"width":24,"height":8,"rotate":12,"backgroundColor":"#00ff00"}}
    ]}]}"##;
    let field = "aב".repeat(26);
    let frames = ["A", "AAAAAAAAAAAA"].map(|x| serde_json::json!({"x": x, "s": field}).to_string());
    let areas = check_rows(ir, &[frames[0].as_bytes(), frames[1].as_bytes()], false);
    assert!((1..=32 * 8).contains(&areas[1]), "{areas:?}");
}

#[test]
fn leaving_tree_order_restores_independent_sibling_draws() {
    // Neither a collapsed group nor an overlay emits a group marker. Both
    // make the previous record list indivisible, even for unchanged rows.
    let ir = br##"{"version":7,"root":[
        {"kind":"if","condition":"collapsed",
         "thenChildren":[{"kind":"stack","axis":"row","style":{"scaleX":0,"width":20,"height":6,"backgroundColor":"#ff0000"}}],
         "elseChildren":[{"kind":"if","condition":"overlay",
            "thenChildren":[{"kind":"stack","axis":"overlay","style":{"width":20,"height":6,"backgroundColor":"#ff0000"}}],
            "elseChildren":[{"kind":"stack","axis":"row","style":{"width":20,"height":6,"backgroundColor":"#ff0000"}}]}]},
        {"kind":"stack","axis":"row","style":{"width":16,"height":6,"backgroundColor":"#00ff00"}},
        {"kind":"stack","axis":"row","style":{"width":12,"height":6,"backgroundColor":"#0000ff"}},
        {"kind":"stack","axis":"row","style":{"width":8,"height":6,"backgroundColor":"#aaaaaa"}}
    ]}"##;
    check_rows(ir, &[br#"{"overlay":true}"#, b"{}", br#"{"collapsed":true}"#, b"{}"], false);
}

#[test]
fn quoted_equality_rechecks_nonempty_replacements() {
    let ir = String::from_utf8_lossy(ROWS).replace(
        r#""condition":"middle""#,
        r#""condition":"state == \"open\"""#,
    );
    let areas = check_rows(ir.as_bytes(), &[
        br#"{"state":"shut"}"#, br#"{"state":"open"}"#,
        br#"{"state":"shut"}"#, br#"{"state":"shut"}"#,
    ], false);
    assert_eq!(&areas[1..], &[18 * 14, 18 * 14, 0]);
}

#[test]
fn numeric_range_endpoints_toggle_the_middle_row_in_both_directions() {
    let ir = String::from_utf8_lossy(ROWS).replace(
        r#""condition":"middle""#,
        r#""condition":"balance >= -0.25 && balance < 1.5e0""#,
    );
    let areas = check_rows(ir.as_bytes(), &[
        br#"{"balance":-0.26}"#,
        br#"{"balance":-0.25}"#,
        br#"{"balance":-0.26}"#,
        br#"{"balance":-0.25}"#,
        br#"{"balance":1.499}"#,
        br#"{"balance":1.5}"#,
        br#"{"balance":1.499}"#,
        br#"{"balance":1.5}"#,
        br#"{"balance":1.5}"#,
    ], false);
    assert_eq!(&areas[1..], &[18 * 14, 18 * 14, 18 * 14, 0, 18 * 14, 18 * 14, 18 * 14, 0]);
}

#[test]
fn changing_a_binding_moves_later_offsets_without_damaging_later_rows() {
    let ir = br#"{"version":7,"root":[
        {"kind":"text","bind":"a","style":{"fontSize":8}},
        {"kind":"text","bind":"b","style":{"fontSize":8}},
        {"kind":"text","bind":"b","style":{"fontSize":8}}
    ]}"#;
    let areas = check_rows(ir, &[
        br#"{"a":"A","b":"B"}"#,
        br#"{"a":"A!","b":"B"}"#,
        br#"{"a":"A","b":"B"}"#,
        br#"{"a":"ABC","b":"B"}"#,
        br#"{"a":"ABC","b":"CC"}"#,
        br#"{"a":"ABC","b":"C\""}"#,
        br#"{"a":"","b":"C"}"#,
    ], false);
    assert!((1..50).contains(&areas[1]), "{areas:?}");
    assert_eq!(areas[1], areas[2]);
}

#[test]
fn unchanged_text_can_move_between_runs_with_different_metrics() {
    let spaced = br#"{"a":"ABC","b":""}"#;
    let plain = br#"{"a":"","b":"ABC"}"#;
    for style in [serde_json::json!({"letterSpacing":3}), serde_json::json!({"fontSize":14})] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"text","style":{"fontSize":10},"parts":[
            {"kind":"expr","value":"a","style":style},{"kind":"expr","value":"b"}]}]}).to_string();
        let areas = check_rows(ir.as_bytes(), &[spaced, plain, spaced, spaced], false);
        assert!(areas[1] > 0 && areas[2] > 0);
        assert_eq!(areas[3], 0);
    }
}

#[test]
fn wrapped_mixed_direction_text_keeps_guest_metrics_across_edits() {
    let inline = br##"{"version":7,"root":[{"kind":"text","style":{"fontSize":10},"parts":[
        {"kind":"expr","value":"a"},{"kind":"expr","value":"b","style":{"foregroundColor":"#ff0000"}}]}]}"##;
    let joined = r#"{"a":"אב fi","b":"ve"}"#.as_bytes();
    let split = r#"{"a":"אב f","b":"ive"}"#.as_bytes();
    check_rows(inline, &[joined, split, joined, r#"{"a":"fi א f","b":"ive"}"#.as_bytes()], false);
    let first = r#"{"a":"אב 12 CD 34"}"#.as_bytes();
    let second = r#"{"a":"AB 12 אב 34"}"#.as_bytes();
    for ir in [
        br#"{"version":7,"root":[{"kind":"text","bind":"a","style":{"width":32,"fontSize":10}}]}"#.as_slice(),
        br#"{"version":7,"root":[{"kind":"text","bind":"a","style":{"width":32,"fontSize":10,"lineHeight":14}}]}"#,
    ] {
        let areas = check_rows(ir, &[first, second, first, first], false);
        assert!(areas[1] > 0 && areas[2] > 0);
        assert_eq!(areas[3], 0);
    }
}

#[test]
fn direct_text_edits_keep_grid_columns_and_directional_gaps() {
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"column",
        "style":{"width":32,"height":20,"classes":["grid","grid-cols-2","gap-x-1"]},"children":[
        {"kind":"text","bind":"a","style":{"fontSize":8}},
        {"kind":"stack","axis":"column","style":{"height":8,"backgroundColor":"#ff0000"}}
    ]}]}"##;
    check_rows(ir, &[br#"{"a":"A"}"#, br#"{"a":"AB"}"#, br#"{"a":"A"}"#], false);
}

#[test]
fn switching_only_gap_classes_moves_the_second_box() {
    let ir = br##"{"version":7,"root":[{"kind":"if","condition":"wide","thenChildren":[
        {"kind":"stack","axis":"row","style":{"classes":["gap-x-2"]},"children":[
            {"kind":"spacer","size":4},
            {"kind":"stack","axis":"column","style":{"width":8,"height":8,"backgroundColor":"#ff0000"}}
        ]}],"elseChildren":[
        {"kind":"stack","axis":"row","children":[
            {"kind":"spacer","size":4},
            {"kind":"stack","axis":"column","style":{"width":8,"height":8,"backgroundColor":"#ff0000"}}
        ]}]}]}"##;
    let areas = check_rows(ir, &[br#"{"wide":true}"#, br#"{"wide":false}"#, br#"{"wide":true}"#], false);
    assert!(areas[1] > 0 && areas[1] == areas[2]);
}

#[test]
fn bound_picture_dimensions_move_the_next_row_and_clear_old_pixels() {
    let ir = br##"{"version":7,"root":[{"kind":"stack","axis":"column","alignItems":"start","children":[
        {"kind":"image","srcBind":"dot"},
        {"kind":"stack","axis":"row","style":{"width":1,"height":1,"backgroundColor":"#00ff00"}}
    ]}]}"##;
    let wide = br#"{"dot":{"width":3,"height":1,"rgba":[255,0,0,255,255,0,0,255,255,0,0,255]}}"#;
    let tall = br#"{"dot":{"width":1,"height":3,"rgba":[255,0,0,255,255,0,0,255,255,0,0,255]}}"#;
    let areas = check_rows(ir, &[wide, tall, tall, wide], false);
    // The wide picture reaches x=3. The marker below the tall picture ends
    // at y=4, and its half-pixel rectangle margin rounds out to y=5.
    assert_eq!(&areas[1..], &[3 * 5, 0, 3 * 5]);
}

#[test]
fn changed_picture_pixels_repaint_even_when_the_record_is_identical() {
    let ir = br#"{"version":7,"root":[{"kind":"image","srcBind":"dot","style":{"width":8,"height":8}}]}"#;
    let areas = check_rows(ir, &[
        br#"{"dot":{"width":1,"height":1,"rgba":[255,0,0,255]}}"#,
        br#"{"dot":{"width":1,"height":1,"rgba":[0,255,0,255]}}"#,
    ], false);
    assert_eq!(areas[1], 64);
}

#[test]
fn changed_bound_path_repaints_the_same_box_beside_cached_text() {
    let ir = br##"{"version":7,"root":[
        {"kind":"image","srcBind":"icon","style":{"width":12,"height":12,"foregroundColor":"#ff0000"}},
        {"kind":"text","content":"A","style":{"fontSize":10}}
    ]}"##;
    let left = br#"{"icon":"path:v1:M 0 0 L 12 0 L 0 12 Z"}"#;
    let right = br#"{"icon":"path:v1:M 0 0 L 12 0 L 12 12 Z"}"#;
    let areas = check_rows(ir, &[left, right, right, left], false);
    assert_eq!(&areas[1..], &[12 * 12, 0, 12 * 12]);
}

#[test]
fn changing_the_first_glyph_in_a_size_bucket_updates_later_masks() {
    let ir = br#"{"version":7,"root":[
        {"kind":"text","bind":"a","style":{"fontSize":12.02}},
        {"kind":"text","content":"B","style":{"fontSize":12}}
    ]}"#;
    check_rows(ir, &[br#"{"a":"B"}"#, br#"{"a":"A"}"#, br#"{"a":"B"}"#], false);
}

#[test]
fn inline_weight_edits_remeasure_and_reuse_each_variable_mask() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 1 << 20];
    let mut bytes = vec![0; font.len() + 64 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut pixels = vec![0; 240 * 64 * 4];
    let mut fresh = vec![0; pixels.len()];
    let mut report = RenderReport::default();
    // Return to the inherited instance between two overrides. Colour keeps
    // both boundaries fixed even when all three runs share an instance.
    for (weight, width, color, masks, measure) in [
        (400, None, "#ff0000", 1, true),
        (700, None, "#ff0000", 1, true),
        (700, None, "#0000ff", 0, false),
        (400, None, "#0000ff", 0, true),
        (700, None, "#0000ff", 0, true),
        (700, Some(75), "#0000ff", 1, true),
        (700, None, "#0000ff", 0, true),
        (700, Some(75), "#0000ff", 0, true),
        (400, Some(75), "#0000ff", 1, true),
        (400, Some(75), "#ff0000", 0, false),
        (400, None, "#ff0000", 0, true),
        (400, Some(100), "#ff0000", 0, false),
        (400, Some(75), "#ff0000", 0, true),
    ] {
        let mut style = serde_json::json!({"fontWeight":weight,"foregroundColor":color});
        if let Some(width) = width { style["fontWidth"] = width.into(); }
        let ir = serde_json::json!({"version":7,"root":[{"kind":"text","style":{"fontSize":32,"fontWidth":100},"parts":[
            {"kind":"literal","value":"AAAA","style":style},
            {"kind":"literal","value":"AA"},
            {"kind":"literal","value":"AA","style":style}]}]}).to_string();
        let mut req = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32, context: core::ptr::null(), context_len: 0,
            font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
            width: 240., height: 64., scale: 1., pixels: pixels.as_mut_ptr(), stride: 240 * 4,
            scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
        };
        // SAFETY: disjoint buffers stay live; only scratch is discarded between calls.
        scratch.fill(0xa5);
        assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
        assert_eq!((cache.rasterized, cache.measured > 0), (masks, measure), "{ir}");
        req.pixels = fresh.as_mut_ptr();
        fresh.fill(0);
        scratch.fill(0x5a);
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        assert!(pixels == fresh, "stale inline pixels: {ir}");
        let frame = host.frame(ir.as_bytes(), b"{}", 240., 64., 1.).unwrap();
        assert!(fresh == inuit::software(&frame), "guest and shaped host differ: {ir}");
    }
}
