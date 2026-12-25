//! An input that names a transparent background draws no fill, so its text and
//! its placeholder can be told from the dark surface around them.

use inuit_abi::{inuit_render, RenderReport, RenderRequest, OK};

const SCREEN: &str = include_str!("../../../examples/dark-field/Search.v7.json");

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn composed_launcher_ink_matches_the_shaped_host() {
    let mut cases = Vec::new();
    for text in ["e\u{301}", "Ae\u{301}B", "x\u{301}", "e\u{301}\u{327}", "e\u{327}\u{301}",
        "E\u{301}\u{327}", "a\u{301}\u{328}", "a\u{328}\u{301}"] {
        for caret in 0..=text.len() {
            for anchor in [0, caret, text.len()] { cases.push((text, caret, anchor)); }
        }
    }
    for spacing in [0., 2.] {
        compare_fields(&cases, spacing, None);
        for range in [[0, 1], [1, 3], [0, 3]] {
            compare_fields(&[("e\u{301}", 0, 0), ("x\u{301}", 0, 0)], spacing, Some(range));
        }
    }
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn mixed_fields_match_the_host_at_run_boundaries() {
    let mut cases = Vec::new();
    for s in ["אב fi", "fi אב", "א fly", "AV אבג", "A א B", "אב AV גד", "fi אב גד fly", "אב fi AV גד",
        "אב  fi   AV גד", "fi  אב   גד fly", "אבfi", "AVאב", "AאבB", "אבffiגד", "אAVב fly",
        "אבfi ", " אבfi", "  אב ffi  ", "fiאב  ", " fi אב ",
        "A אב 12 גד B", "אב 123 Space", "Aאב12", "אב1A2גד3B", "12 אב fi", "fi 1 אב 23 ",
        "אב 12.3 A", "A אב 1,234", "אב, A", "A, אב", "אב 12.3", "אב.גד",
        "אב -12.3 A", "A אב +42", "אב 4-5", "אב $12.30", "A אב 20% B", "אב #42", "A אב $$12%% B",
        "אב ₪12.30", "A אב 12€ B", "אב £$2%", "אב 4−5", "A אב −12", "אב ₪ € A",
        "א1oﬃ", "ﬀ אב 1", "אב ﬂ 12", "ﬃאבﬄ", "A אב ﬃ", "אA\u{200b}f\u{200b}i"] {
        for caret in s.char_indices().map(|(i, _)| i).chain([s.len()]) {
            for anchor in [0, caret, s.len()] { cases.push((s, caret, anchor)); }
        }
    }
    for spacing in [0., 2.] { compare_fields(&cases, spacing, None); }
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn composed_fields_keep_visual_selections_across_accents() {
    let mut cases = Vec::new();
    for text in ["אe\u{301}", "e\u{301}אב", "אéב", "אe\u{301}ב", "e\u{301}אבe\u{301}", "Ae\u{301}B"] {
        for caret in 0..=text.len() {
            for anchor in 0..=text.len() { cases.push((text, caret, anchor)); }
        }
    }
    for spacing in [0., -4., -6.] { compare_fields(&cases, spacing, None); }
}

#[test]
fn missing_hebrew_matches_the_host_during_typing_and_selection() {
    let text = "אtt12בB";
    let mut cases = Vec::new();
    for caret in text.char_indices().map(|(i, _)| i).chain([text.len()]) {
        if caret != 0 { cases.push((&text[..caret], caret, caret)); }
        for anchor in [0, 2, text.len()] { cases.push((text, caret, anchor)); }
    }
    for spacing in [0., -4.] {
        compare_font(FONT.to_vec(), &cases, spacing, None);
    }
}

#[test]
fn mixed_fields_keep_missing_symbols_and_retreating_ink_aligned() {
    let instrument = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    for (font, text, spacing) in [(instrument.as_slice(), "א₪a", -4.), (instrument.as_slice(), "א₪12.3", 0.),
        (FONT, "אב fi", -12.), (FONT, "א₪12", -1.)] {
        let cases: Vec<_> = (0..=text.len()).flat_map(|caret| (0..=text.len()).map(move |anchor| (text, caret, anchor))).collect();
        compare_font(font.to_vec(), &cases, spacing, None);
    }
}

#[test]
fn mixed_fields_distinguish_directional_marks_joiners_and_tabs() {
    let mut cases = Vec::new();
    for text in ["אa\u{200f}b", "אA\u{200e}V", "אA\u{200b}V", "אa\u{200d}B", "אf\u{200c}i", "אa\tB", "a\u{200f}bא",
        "אa\u{301}\u{200f}b", "אa\u{5b0}\u{200d}B", "אa\u{301}\u{200f}", "אa\u{5b0}\u{200d}",
        "אa\u{200f}b\u{301}", "אa\u{5b0}\u{200d}B\u{301}", "אa\u{200d}q\u{323}", "אa\u{200b}i\u{308}",
        "אa\u{200b}\u{200d}a\u{300}", "אA\u{200f}\u{200d}i\u{308}", "אf\u{200c}\u{200b}i\u{301}",
        "א\u{200b}\u{200d}q\u{300}", "אa\u{200f}\u{200d}b\u{301}", "אa\u{200b}\u{200d}e\u{5b0}",
        "אA\u{200b}\u{2060}V", "אA\u{200b}\u{200f}V", "אA\u{200d}\u{200c}V",
        "אa\u{200e}\u{200d}", "א\u{61c}\u{200d}B", "\u{200e}אa", "\u{200d}\u{200d}aא",
        "א\u{200b}a", "א\u{200d}b", "אa\u{200b}", "אa\u{200f}", "אa\u{200d}", "\u{200f}aא", "אa\u{61c}b"] {
        for caret in 0..=text.len() {
            for anchor in 0..=text.len() { cases.push((text, caret, anchor)); }
        }
    }
    for spacing in [2., -4.] { compare_font(FONT.to_vec(), &cases, spacing, None); }
    compare_font(FONT.to_vec(), &[("iM", 1, 0)], -8., None);
    // The leading joiner retreats before the origin. The second control
    // separates the marked final letter from the preceding Latin run.
    let text = "\u{200d}אa\u{200f}b\u{301}";
    compare_font(FONT.to_vec(), &[(text, 3, text.len()), (text, text.len(), 0)], -8., Some([0, text.len()]));
}

#[test]
fn a_retreating_caret_uses_left_padding_before_moving_the_field() {
    let mut host = inuit::Host::new(FONT.to_vec(), 0).unwrap();
    let data = serde_json::json!({"s":"\u{200d}\u{200d}aא","inuit":{"fields":{"#0":{"caret":6,"anchor":0,"marked":[0,6]}}}}).to_string();
    for scale in [1., 2.] {
        for (left, origin) in [(0, 4.), (2, 4.), (6, 6.)] {
            let ir = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"s","style":{
                "width":96,"height":32,"padding":0,"paddingLeft":left,"letterSpacing":-4
            }}]}).to_string();
            let frame = host.frame(ir.as_bytes(), data.as_bytes(), 96., 32., scale).unwrap();
            let field = frame.layout.nodes[1];
            let bar = field.caret.unwrap();
            let x = (origin - 4.) * scale;
            assert_eq!(field.text_origin.0, origin * scale);
            assert_eq!(bar.anchor_x, origin * scale);
            assert_eq!(bar.marked, Some((x, origin * scale)));
            assert_eq!(inuit::caret_rect(&frame).map(|(x, _, w, _)| (x, w)), Some((x, scale)));
        }
    }
}

#[test]
fn mixed_pair_selections_follow_the_fonts_substitution_table() {
    let mut cases = Vec::new();
    for text in ["אf\u{200b}i", "אf\u{200d}i", "אf\u{200e}i", "אf\u{200c}i", "אf\u{200f}i", "אf\ti",
        "אf\u{200d}f", "אf\u{200b}l", "אt\u{200e}t", "אf\u{200c}f", "אf\u{200f}l", "אt\tt",
        "אffi f\u{200b}l", "אffl f\u{200d}f", "אf\u{200b}fi", "אff\u{200d}l", "אf\u{200d}f\u{200d}i",
        "אf\u{200b}\u{200d}fi", "אff\u{200d}\u{200d}l", "אf\u{feff}\u{200c}i",
        "אff\u{2060}\u{200e}i\u{301}", "אffi\u{200b}\u{200d}l\u{30c}",
        "אf\u{200b}ff\u{200b}l", "אt\u{200b}tt", "אf\u{200c}fi"] {
        for caret in 0..=text.len() {
            for anchor in 0..=text.len() { cases.push((text, caret, anchor)); }
        }
    }
    // Keep the presentation glyph in cmap, but disable the liga lookup.
    let mut control = FONT.to_vec();
    let gsub = control[12..].chunks_exact_mut(16).find(|entry| &entry[..4] == b"GSUB").unwrap();
    gsub[..4].copy_from_slice(b"NONE");
    // Geist prefers ff plus i. Instrument Sans takes all three letters.
    let instrument = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    for spacing in [2., -4.] {
        compare_font(FONT.to_vec(), &cases, spacing, None);
        compare_font(instrument.to_vec(), &cases, spacing, None);
        compare_font(control.clone(), &cases, spacing, None);
        // Without GSUB neither fi nor the dotless j can replace a marked base.
        compare_font(control.clone(), &[("אf\u{200b}i\u{301}", 9, 2), ("אa\u{200d}j\u{301}", 9, 2)], spacing, None);
        compare_font(instrument.to_vec(), &[("אa\u{200d}j\u{301}", 9, 2)], spacing, None);
    }
}

#[test]
fn mixed_fields_keep_a_missing_mark_inside_the_latin_cell() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let mut cases = Vec::new();
    for text in ["אa\u{5b0}", "אa\u{350}", "אq\u{323}B", "a\u{5b0}א"] {
        for caret in 0..=text.len() {
            for anchor in 0..=text.len() { cases.push((text, caret, anchor)); }
        }
    }
    for spacing in [0., -4.] {
        compare_font(font.to_vec(), &cases, spacing, None);
        compare_font(font.to_vec(), &[("אa\u{5b0}", 5, 5)], spacing, Some([2, 5]));
    }
}

#[test]
fn missing_accent_advances_ink_without_splitting_the_field_grapheme() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    assert_eq!(inuit_text::Face::new(font, 0, 400).unwrap().glyph('\u{323}'), 0);
    let text = "q\u{323}B";
    let cases: Vec<_> = (0..=text.len()).flat_map(|caret| (0..=text.len()).map(move |anchor| (text, caret, anchor))).collect();
    for spacing in [0., -1., -4., -6.] {
        compare_font(font.to_vec(), &cases, spacing, None);
        compare_font(font.to_vec(), &[(text, 3, 3)], spacing, Some([0, 3]));
    }
}

#[test]
fn terminal_joiners_keep_the_marked_field_edge_without_a_pair() {
    for text in ["f\u{200d}", "x\u{200d}", "fx\u{200d}", "f\u{200d}x"] {
        let end = text.len();
        compare_font(FONT.to_vec(), &[(text, 0, end), (text, end, 0)], -2., Some([0, end]));
    }
}

fn compare_fields(cases: &[(&str, usize, usize)], spacing: f32, marked: Option<[usize; 2]>) {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    compare_font(std::fs::read(path).unwrap(), cases, spacing, marked);
}

fn compare_font(font: Vec<u8>, cases: &[(&str, usize, usize)], spacing: f32, marked: Option<[usize; 2]>) {
    use inuit_abi::{RenderCache, inuit_render_cached};
    let face = inuit_text::Face::new(&font, 0, 400).unwrap();
    assert_ne!(face.glyph('\u{301}'), 0);
    assert_ne!(face.glyph('é'), 0);
    let mut host = inuit::Host::new(font.clone(), 0).unwrap();
    let source = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"query","style":{"width":643,"height":16,"padding":0,"fontSize":16,"lineHeight":16,"letterSpacing":spacing,"foregroundColor":"#000000","backgroundColor":"#ffffff","cornerRadius":0}}]}).to_string();
    let ir = source.as_bytes();
    let mut scratch = vec![0; 1 << 20];
    let mut bytes = vec![0; font.len() + 128 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut retained = vec![0; 643 * 16 * 4];
    for &(query, caret, anchor) in cases {
        let data = serde_json::json!({"query":query,"inuit":{"fields":{"#0":{"caret":caret,"anchor":anchor,"marked":marked}}}}).to_string();
        let frame = host.frame(ir, data.as_bytes(), 643., 16., 1.).unwrap();
        if query == "e\u{301}" {
            let [glyph] = frame.layout.nodes[1].text.unwrap().glyphs else { panic!("expected one host glyph") };
            assert_eq!(glyph.glyph, face.glyph('é'));
        }
        assert!(inuit::caret_rect(&frame).is_some());
        let expected = inuit::software(&frame);
        let mut direct = vec![0; retained.len()];
        let mut req = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
            context: data.as_ptr(), context_len: data.len() as u32,
            font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
            width: 643., height: 16., scale: 1., pixels: direct.as_mut_ptr(), stride: 643 * 4,
            scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
        };
        let mut report = RenderReport::default();
        // SAFETY: all buffers are disjoint and the cache and retained pixels survive each call.
        assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
        req.pixels = retained.as_mut_ptr();
        for _ in 0..2 {
            scratch.fill(0xa5);
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
            assert!(direct == retained, "caret={caret} anchor={anchor}");
        }
        assert_eq!((cache.measured, cache.rasterized, cache.repainted), (0, 0, 0));
        let diff = direct.chunks_exact(4).zip(expected.chunks_exact(4)).filter(|(a, b)| a != b).count();
        assert_eq!(diff, 0, "{query:?} caret={caret} anchor={anchor} spacing={spacing} marked={marked:?}");
    }
}

/// Draws the screen, 300 by 80 points at scale 2, with `query` as the text of
/// the input, and gives the pixels: blue, green and red for each.
fn draw(query: &str) -> (u32, RenderReport, Vec<u8>) {
    let context = format!(r#"{{"query":"{query}"}}"#);
    let mut scratch = vec![0u8; 256 * 1024];
    let mut pixels = vec![0u8; 600 * 160 * 4];
    let request = RenderRequest {
        view_ir: SCREEN.as_ptr(),
        view_ir_len: SCREEN.len() as u32,
        context: context.as_ptr(),
        context_len: context.len() as u32,
        width: 300.0,
        height: 80.0,
        scale: 2.0,
        font: FONT.as_ptr(),
        font_len: FONT.len() as u32,
        font_index: 0,
        scratch: scratch.as_mut_ptr(),
        scratch_len: scratch.len() as u32,
        pixels: pixels.as_mut_ptr(),
        stride: 600 * 4,
    };
    let mut report = RenderReport::default();
    // SAFETY: every buffer is alive and as long as its length says.
    let code = unsafe { inuit_render(&request, &mut report) };
    (code, report, pixels)
}

/// Blue, green and red of one pixel.
fn colour(pixels: &[u8], x: usize, y: usize) -> [u8; 3] {
    let at = (y * 600 + x) * 4;
    [pixels[at], pixels[at + 1], pixels[at + 2]]
}

#[test]
fn an_input_with_no_fill_keeps_its_text_apart_from_a_dark_surface() {
    // The input in device pixels: 16 points of padding around it, 268 points
    // wide and 38 points tall.
    const LEFT: usize = 32;
    const TOP: usize = 32;
    const RIGHT: usize = 568;
    const BOTTOM: usize = 108;
    const SURFACE: [u8; 3] = [0x2e, 0x1e, 0x1e];

    // The query is drawn in its own colour. The placeholder is drawn fainter,
    // and must still be lighter than the surface.
    for (query, lightest_at_least) in [("files", 0xe0), ("", 0x50)] {
        let (code, report, pixels) = draw(query);
        assert_eq!((code, report.code, report.warnings), (OK, OK, 0));
        assert_eq!(colour(&pixels, 4, 4), SURFACE, "the surface is `#1e1e2e`");
        // A pixel of the input where no glyph is shows the surface: no fill
        // was drawn over it.
        assert_eq!(colour(&pixels, 540, 70), SURFACE, "the input has no fill");

        let mut apart = 0;
        let mut lightest = 0;
        for y in TOP..BOTTOM {
            for x in LEFT..RIGHT {
                let pixel = colour(&pixels, x, y);
                if pixel == SURFACE {
                    continue;
                }
                apart += 1;
                lightest = lightest.max(pixel[0]).max(pixel[1]).max(pixel[2]);
            }
        }
        let shown = if query.is_empty() { "the placeholder" } else { "the query" };
        assert!(apart > 300, "{shown}: only {apart} pixels of the input differ from the surface");
        assert!(
            lightest >= lightest_at_least,
            "{shown}: its lightest pixel is {lightest:#x}, under {lightest_at_least:#x}"
        );
    }
}
