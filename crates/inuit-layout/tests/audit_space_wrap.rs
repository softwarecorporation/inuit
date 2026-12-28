use inuit_core::{read_view_ir, scratch::Scratch};
use inuit_layout::layout;
use inuit_text::{Face, SingleFace, TextMeasurer};

#[test]
fn plain_single_line_stops_follow_the_first_strong_character() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s",
        "style":{"width":96,"height":32,"padding":0,"fontSize":16}}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let digit = face.advance(face.glyph('1')) * 16.;
    for (text, rtl) in [("א", true), ("1א", true), ("1ب", true), ("1", false)] {
        let stops = || text.char_indices().map(|(i, _)| i).chain([text.len()]);
        for anchor in stops() {
            for caret in stops() {
                let data = format!(r##"{{"s":"{text}","inuit":{{"fields":{{"#0":{{"caret":{caret},"anchor":{anchor}}}}}}}}}"##);
                let mut bytes = vec![0; 64 * 1024];
                let scratch = &mut Scratch::new(&mut bytes);
                let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
                let field = layout(&screen, 96., 32., &mut SingleFace(&face), scratch).unwrap().nodes[1];
                let width = field.text.unwrap().width;
                if rtl && text.starts_with('1') {
                    let ink = field.text.unwrap().glyphs;
                    let cells = field.cells();
                    assert_eq!((cells[0].start, cells[1].start), (1, 0));
                    assert_eq!(ink[1].glyph, face.glyph('1'));
                    assert_eq!(ink[1].x, cells[1].left);
                    assert!((cells[1].right - cells[1].left - digit).abs() < 0.001);
                }
                let expected = |at| {
                    let advance = if at == 0 { 0. } else if at == 1 { digit } else { width };
                    if rtl { 96. - f32::from(caret == 0) - advance } else { advance }
                };
                let bar = field.caret.unwrap();
                assert!((bar.x - expected(caret)).abs() < 0.001, "{text} {anchor}->{caret}: {bar:?}");
                assert!((bar.anchor_x - expected(anchor)).abs() < 0.001, "{text} {anchor}->{caret}: {bar:?}");
            }
        }
    }
}

#[test]
fn rtl_numbers_marks_and_trailing_spaces_survive_caret_reuse() {
    use inuit_layout::{Memo, layout_cached, layout_cached_borrowed};
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s",
        "style":{"width":96,"height":32,"padding":0,"fontSize":16}}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut font = SingleFace(&face);
    let mut bytes = vec![0; 128 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let data = r##"{"s":"123אַב  ","inuit":{"fields":{"#0":{"anchor":1,"caret":11}}}}"##;
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let mut memo = vec![Memo::default(); screen.nodes.len()];
    let initial = layout_cached(&screen, 96., 32., &mut font, scratch, &mut memo, &[]).unwrap();
    let field = initial.nodes[1];
    let cells = field.cells();
    assert_eq!(cells.iter().map(|c| c.start).collect::<Vec<_>>(), [10, 9, 7, 3, 0, 1, 2]);
    assert_eq!((cells[3].end, cells[3].glyph_end), (7, 3));
    let glyphs = field.text.unwrap().glyphs;
    let node = &screen.nodes[1];
    let source = font.measure_styled(node.text, &node.style, f32::INFINITY, scratch).unwrap().glyphs;
    assert!(((glyphs[2].x - glyphs[1].x) - (source[4].x - source[3].x)).abs() < 0.001);
    assert_eq!(glyphs[2].baseline, source[4].baseline);
    for (i, ch) in "123".chars().enumerate() {
        assert_eq!(glyphs[3 + i].glyph, face.glyph(ch));
        assert_eq!(glyphs[3 + i].x, cells[4 + i].left);
    }
    let x = field.text_origin.0;
    let caret = field.caret.unwrap();
    assert!((caret.x - (x - 2. * face.advance(face.glyph(' ')) * 16.)).abs() < 0.001);
    assert!((caret.anchor_x - (x + cells[5].left)).abs() < 0.001);

    let next = r##"{"s":"123אַב  ","inuit":{"fields":{"#0":{"anchor":11,"caret":5}}}}"##;
    let screen = read_view_ir(ir, Some(next.as_bytes()), 1., scratch).unwrap();
    for entry in &mut memo { entry.invalidate_caret(); }
    let mut borrowed = memo.clone();
    let copied = layout_cached(&screen, 96., 32., &mut font, scratch, &mut memo, initial.nodes).unwrap();
    let lent = layout_cached_borrowed(&screen, 96., 32., &mut font, scratch, &mut borrowed, initial.nodes).unwrap();
    let cold = layout(&screen, 96., 32., &mut font, scratch).unwrap();
    assert_eq!(copied.nodes[1], cold.nodes[1]);
    assert_eq!(lent.nodes[1], cold.nodes[1]);
    // The guest snapshot retains glyphs but drops frame-local cells.
    let mut snapshot = initial.nodes.to_vec();
    snapshot[1].plain_cells = &[];
    for entry in &mut memo { entry.invalidate_caret(); }
    let restored = layout_cached(&screen, 96., 32., &mut font, scratch, &mut memo, &snapshot).unwrap();
    assert_eq!(restored.nodes[1], cold.nodes[1]);
    assert!((cold.nodes[1].caret.unwrap().x - (x + cells[3].right)).abs() < 0.001);
}

#[test]
fn single_line_fields_fit_a_shared_layout_budget() {
    let rows = [r#"{"kind":"input","bind":"s"}"#; 128].join(",");
    let ir = format!(r#"{{"version":7,"root":[{rows}]}}"#);
    let data = r#"{"s":"A אב 12 גד B"}"#;
    let mut input = vec![0; 1024 * 1024];
    let screen = read_view_ir(ir.as_bytes(), Some(data.as_bytes()), 1., &mut Scratch::new(&mut input)).unwrap();
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut bytes = vec![0; 192 * 1024];
    let placed = layout(&screen, 96., 8192., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(placed.nodes.iter().filter(|n| n.cells().len() == 12).count(), 128);
}

#[test]
fn attached_joiners_fit_one_cell_per_stop() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"padding":0,"fontSize":20}}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let data = format!(r#"{{"s":"א{}"}}"#, "f\u{200d}\u{200d}i".repeat(512));
    let mut input = vec![0; 64 * 1024];
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., &mut Scratch::new(&mut input)).unwrap();
    let mut bytes = vec![0; 160 * 1024];
    let placed = layout(&screen, 320., 32., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap();
    let cells = placed.nodes[1].cells();
    assert_eq!(cells.len(), 1025);
    assert_eq!((cells[0].start, cells[1].start, cells[1024].start), (2, 9, 0));
}

#[test]
fn repeated_rtl_probes_fit_one_visual_line() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s",
        "style":{"padding":0,"fontSize":16}}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let data = format!(r#"{{"s":"{}"}}"#, "123אַב  ".repeat(512));
    let mut input = vec![0; 128 * 1024];
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., &mut Scratch::new(&mut input)).unwrap();
    let mut bytes = vec![0; 512 * 1024];
    let placed = layout(&screen, 96., 32., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap();
    let field = placed.nodes[1];
    assert_eq!(field.cells().len(), 7 * 512);
    assert_eq!(field.text.unwrap().glyphs.len(), 6 * 512);
}

#[test]
fn missing_hebrew_keeps_visual_stops_in_mixed_words_and_separate_runs() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s"}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut bytes = vec![0; 64 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let data = r##"{"s":"אab","inuit":{"fields":{"#0":{"caret":2}}}}"##;
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 96., 32., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let [a, b, alef] = field.cells() else { panic!("expected three visual stops") };
    assert_eq!((a.start, b.start, alef.start, alef.end, alef.level), (2, 3, 0, 2, 1));
    let ink = field.text.unwrap().glyphs;
    assert_eq!((ink[0].glyph, ink[1].glyph, ink[2].glyph), (face.glyph('a'), face.glyph('b'), 0));
    assert_eq!(alef.right, alef.left + face.advance(0) * screen.nodes[1].style.font_size);

    let data = r#"{"s":"א ab"}"#;
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 96., 32., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    assert_eq!(field.cells().len(), 4);
    let ink = field.text.unwrap().glyphs;
    assert_eq!((ink[0].glyph, ink[1].glyph), (face.glyph('a'), face.glyph('b')));

    // The two missing spacing characters still have distinct byte ranges.
    let face = Face::new(include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf"), 0, 400).unwrap();
    let screen = read_view_ir(ir, Some(r#"{"s":"א₪a"}"#.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 96., 32., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let [a, shekel, alef] = field.cells() else { panic!("expected three visual cells") };
    assert_eq!((a.start, shekel.start, shekel.end, alef.start), (5, 2, 5, 0));
    let ink = field.text.unwrap().glyphs;
    assert_eq!((ink[0].glyph, ink[1].glyph, ink[2].glyph), (face.glyph('a'), 0, 0));
}

#[test]
fn mixed_field_moves_the_whole_accent_cluster_past_missing_hebrew() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"letterSpacing":-1}}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut bytes = vec![0; 64 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let data = r#"{"s":"אx\u0301\u0302"}"#;
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 96., 32., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let [latin, hebrew] = field.cells() else { panic!("expected two graphemes") };
    assert_eq!((latin.start, latin.end, latin.glyph_end, latin.span), (2, 7, 3, 0));
    assert_eq!((hebrew.start, hebrew.end, hebrew.glyph_end, hebrew.span), (0, 2, 4, 0));
    let [base, acute, circumflex, missing] = field.text.unwrap().glyphs else { panic!("lost attachment") };
    assert_eq!((base.glyph, missing.glyph), (face.glyph('x'), 0));
    assert_eq!((acute.glyph, circumflex.glyph), (face.glyph('\u{301}'), face.glyph('\u{302}')));
    assert_eq!(base.x, 0.);

    let data = r#"{"s":"אa\u05b0"}"#;
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 96., 32., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let [latin, hebrew] = field.cells() else { panic!("a missing mark must not add a caret stop") };
    assert_eq!((latin.start, latin.end, latin.glyph_end, hebrew.start), (2, 5, 2, 0));
    let [base, mark, alef] = field.text.unwrap().glyphs else { panic!("lost missing mark") };
    assert_eq!((base.glyph, mark.glyph, alef.glyph), (face.glyph('a'), 0, 0));
    assert_eq!(latin.right, mark.x + face.advance(0) * screen.nodes[1].style.font_size);
}

#[test]
fn plain_selection_and_composition_fit_the_same_scratch_as_ink() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"width":280,"height":48}}]}"#;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let used = |caret, anchor, start, end| {
        let data = format!(r##"{{"s":"{}","inuit":{{"fields":{{"#0":{{"caret":{caret},"anchor":{anchor},"marked":[{start},{end}]}}}}}}}}"##, "abc ".repeat(1024));
        let mut input = vec![0; 256 * 1024];
        let screen = read_view_ir(ir, Some(data.as_bytes()), 1., &mut Scratch::new(&mut input)).unwrap();
        let mut bytes = vec![0; 1024 * 1024];
        let scratch = &mut Scratch::new(&mut bytes);
        let placed = layout(&screen, 320., 64., &mut SingleFace(&face), scratch).unwrap();
        let caret = placed.nodes[1].caret.unwrap();
        let (from, to) = caret.marked.unwrap();
        assert!(caret.anchor_x < from && from < to && to < caret.x);
        scratch.used()
    };
    assert_eq!(used(4096, 3071, 3327, 3839), used(4094, 3070, 3326, 3838));
}

#[test]
fn plain_pens_match_prefix_widths_across_utf8_and_blanks() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s",
        "style":{"width":280,"height":48,"padding":0,"fontSize":17,"letterSpacing":0.75}}]}"#;
    let data = r##"{"s":"AVé \t  ","inuit":{"fields":{"#0":{"caret":8,"anchor":3,"marked":[4,6]}}}}"##;
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut bytes = vec![0; 256 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let placed = layout(&screen, 320., 64., &mut SingleFace(&face), scratch).unwrap();
    let caret = placed.nodes[1].caret.unwrap();
    let mut pen = |prefix: &str| SingleFace(&face).measure_styled(&format!("{prefix}\x01"),
        &screen.nodes[1].style, f32::INFINITY, scratch).unwrap().width;
    let before = placed.nodes[1].text.unwrap().pen_before(screen.nodes[1].text, 2);
    assert_eq!(caret.anchor_x, before.unwrap_or_else(|| pen("AV")), "byte 3 is inside é");
    assert_eq!(caret.marked, Some((pen("AVé"), pen("AVé \t"))));
    let style = screen.nodes[1].style;
    let end = pen("AVé \t  ") - style.letter_spacing;
    assert!((caret.x - end).abs() < 0.001);
}

#[test]
fn a_link_after_a_full_row_starts_at_its_first_glyph() {
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    for separator in [" ", "  ", "\\t"] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"text","style":{{"fontSize":20,"width":36}},"parts":[
            {{"kind":"literal","value":"abc{separator}"}},
            {{"kind":"literal","value":"d","link":"next","onClick":"/next"}}]}}]}}"#);
        let mut bytes = vec![0; 64 * 1024];
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir.as_bytes(), None, 1., scratch).unwrap();
        let placed = layout(&screen, 36., 120., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let text = placed.text.unwrap();
        assert_eq!(text.lines, 2);
        let link = placed.cells().last().unwrap();
        assert_eq!(link.span, 1);
        assert_eq!(link.left, text.glyphs[3].x, "{separator:?}: {:?}", placed.cells());
        assert_eq!(link.top, text.height / 2.);
    }
}

#[test]
fn rtl_mark_and_accents_share_tracking_in_reverse_order() {
    use inuit_layout::{field_hit, field_position};
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    for text in ["x\u{200f}\u{301}W", "x\u{200f}\u{301}\u{308}W"] {
        for letter_spacing in [-2., 2.] {
            for line_clamp in [0, 2] {
                let style = inuit_core::tree::Style { font_size: 20., letter_spacing, line_clamp,
                    ..inuit_core::tree::Style::plain_text(1.) };
                let mut bytes = [0; 8192];
                let scratch = &mut Scratch::new(&mut bytes);
                let cells = inuit_text::plain_cells(&face, text, &style, 128., scratch).unwrap();
                let line = cells[0].bottom;
                let edge = 12. + 2. * letter_spacing;
                let middle = edge - letter_spacing / 2.;
                assert_eq!(field_position(text, cells, line, 1), (edge, 0.));
                assert_eq!(field_position(text, cells, line, 4), (middle, 0.));
                assert_eq!(field_hit(text, cells, line, middle, 0.), 4);
                assert_eq!(field_hit(text, cells, line, edge, 0.), 1);

                let cells = inuit_text::plain_cells(&face, text, &style, 1., scratch).unwrap();
                if line_clamp == 0 {
                    assert_eq!(field_position(text, cells, line, 1), (0., line));
                    assert_eq!(field_hit(text, cells, line, 0., line), 1);
                    assert_eq!(field_position(text, cells, line, text.len() - 1), (0., 2. * line));
                } else {
                    assert_eq!(cells.last().unwrap().end, 1);
                    assert_eq!(field_position(text, cells, line, 1), (12., 0.));
                }
            }
        }
    }
}

#[test]
fn joined_fields_wrap_at_the_same_byte_with_and_without_a_line_limit() {
    let mono = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let instrument = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    for (font, text, width, next) in [(mono.as_slice(), "a👩‍👧b", 36., 12), (instrument.as_slice(), "x-\u{301}W", 18., 4)] {
        let face = Face::new(font, 0, 400).unwrap();
        for line_clamp in [0, 2] {
            let style = inuit_core::tree::Style { font_size: 20., line_clamp, ..inuit_core::tree::Style::plain_text(1.) };
            let mut bytes = [0; 8192];
            let cells = inuit_text::plain_cells(&face, text, &style, width, &mut Scratch::new(&mut bytes)).unwrap();
            let line = cells[0].bottom;
            if line_clamp == 2 && next == 4 {
                assert_eq!(cells.last().unwrap().end, next);
            } else {
                assert_eq!(inuit_layout::field_position(text, cells, line, next), (0., line));
                assert_eq!(inuit_layout::field_hit(text, cells, line, 0., line), next);
            }
        }
    }
    let face = Face::new(mono, 0, 400).unwrap();
    let style = inuit_core::tree::Style { font_size: 20., ..inuit_core::tree::Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    let cells = inuit_text::plain_cells(&face, "a👩‍👧b", &style, 120., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(inuit_layout::field_hit("a👩‍👧b", cells, cells[0].bottom, 23., 0.), 12);
    let flags = "x🇨🇦🇯🇵🇳y";
    let cells = inuit_text::plain_cells(&face, flags, &style, 120., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(cells.iter().map(|c| c.start).collect::<Vec<_>>(), [0, 1, 9, 17, 21]);
    for x in 0..120 {
        let at = inuit_layout::field_hit(flags, cells, cells[0].bottom, x as f32, 0.);
        assert!(inuit_core::edit::is_grapheme_boundary(flags, at));
    }
}

#[test]
fn an_ellipsis_only_field_fits_without_reshaping_the_hidden_word() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":12,"height":32,"fontSize":20,"padding":0,"lineClamp":1}}]}"#;
    let data = format!(r#"{{"s":"{}"}}"#, "א".repeat(1024));
    let mut input = [0; 16384];
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., &mut Scratch::new(&mut input)).unwrap();
    let mut bytes = [0; 32768];
    let field = layout(&screen, 12., 32., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap().nodes[1];
    assert!(field.cells().is_empty());
    let [marker] = field.text.unwrap().glyphs else { panic!("expected only the marker") };
    assert_eq!(marker.glyph, face.glyph('…'));
}

#[test]
fn a_soft_wrap_can_split_adjacent_blanks_between_two_ink_rows() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":25,"height":96,"fontSize":20,"lineHeight":24,"padding":0}}]}"#;
    for (data, byte) in [(r#"{"s":"a\t x\nא"}"#, 2), (r#"{"s":"ab  x\nא"}"#, 3)] {
        let mut bytes = [0; 4096];
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
        let field = layout(&screen, 25., 96., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let cells = field.cells();
        assert_eq!(inuit_layout::field_hit(screen.nodes[1].text, cells, 24., 0., 24.), byte);
        let blank = cells.iter().find(|c| c.start == byte).unwrap();
        assert_eq!((blank.left, blank.top), (0., 24.));
        assert_eq!(cells.iter().find(|c| c.start == byte + 1).unwrap().left, blank.right);
    }
}

#[test]
fn ascii_punctuation_preserves_the_next_hebrew_paragraphs_visual_stops() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"textAlign":"center","height":120,"fontSize":20,"lineHeight":24,"padding":0}}]}"#;
    let short = r#"{"s":"ab! \n\n\nכח"}"#;
    let long = r#"{"s":"abcdefghi!  \n  \nאבגדאת"}"#;
    for (data, width, top) in [(short, 38., 96.), (short, 96., 72.), (long, 192., 48.)] {
        let mut bytes = [0; 8192];
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
        let field = layout(&screen, width, 120., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let text = screen.nodes[1].text;
        assert_eq!(field.cells().last().unwrap().top, top);
        assert_eq!(inuit_layout::field_hit(text, field.cells(), 24., -field.text_origin.0, top), text.len());
    }
}

#[test]
fn a_tab_only_row_keeps_rtl_stops_without_a_glyph() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":36,"height":96,"fontSize":20,"lineHeight":24,"padding":0}}]}"#;
    let data = r#"{"s":"א\t\tא"}"#;
    let mut bytes = [0; 4096];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 36., 96., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let cells = field.cells();
    assert_eq!(cells.iter().map(|c| (c.start, c.level, c.top, c.glyph_end)).collect::<Vec<_>>(),
        [(2, 1, 0., 0), (0, 1, 0., 1), (3, 1, 24., 1), (4, 1, 48., 2)]);
    assert_eq!(cells[2].right, cells[1].right);
    assert_eq!(inuit_layout::field_hit("א\t\tא", cells, 24., 0., 48.), 6);

    let data = r#"{"s":"א\t\tא\na"}"#;
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 36., 96., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let cells = field.cells();
    assert_eq!(cells.iter().map(|c| (c.start, c.level, c.top, c.glyph_end)).collect::<Vec<_>>(),
        [(2, 1, 0., 0), (0, 1, 0., 1), (3, 1, 24., 1), (6, 1, 48., 1), (4, 1, 48., 2), (7, 0, 72., 3)]);
    assert_eq!(cells[3].left, cells[3].right);
}

#[test]
fn joined_latin_letters_keep_visual_stops_in_a_multiline_hebrew_field() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let text = "אf\u{200d}\u{200d}i";
    let data = format!(r#"{{"s":"{text}"}}"#);
    for (width, clamp) in [(120, 0), (120, 2), (36, 0), (34, 2)] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"input","bind":"s","multiline":true,
            "style":{{"width":{width},"height":96,"fontSize":20,"lineHeight":24,"padding":0,"lineClamp":{clamp}}}}}]}}"#);
        let mut bytes = [0; 32768];
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir.as_bytes(), Some(data.as_bytes()), 1., scratch).unwrap();
        let field = layout(&screen, 120., 96., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let cells = field.cells();
        assert_eq!(field.text.unwrap().lines, 1);
        assert_eq!(cells.iter().map(|c| c.start).collect::<Vec<_>>(), [2, 9, 0]);
        assert_eq!(field.text.unwrap().width, 34.);
        assert_eq!(inuit_layout::field_hit(text, cells, 24., 12., 0.), 9);
        assert_eq!(inuit_layout::field_hit(text, cells, 24., 34., 0.), 0);
    }
}

#[test]
fn a_wrapped_latin_letter_aligns_to_the_hebrew_row_after_a_joiner() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let text = "אf\u{200d}\u{200d}i";
    let data = format!(r#"{{"s":"{text}"}}"#);
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":24,"height":96,"fontSize":20,"lineHeight":24,"letterSpacing":-3,"padding":0,"lineClamp":2}}]}"#;
    let mut bytes = [0; 32768];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 120., 96., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let cells = field.cells();
    assert_eq!(cells.iter().map(|c| (c.start, c.left, c.top)).collect::<Vec<_>>(),
        [(2, 0., 0.), (0, 12., 0.), (9, 7., 24.)]);
    assert_eq!(inuit_layout::field_hit(text, cells, 24., 13., 24.), 9);
    assert_eq!(inuit_layout::field_hit(text, cells, 24., 14., 24.), 10);
}

#[test]
fn a_wrapped_field_keeps_paragraph_levels_but_orders_each_row_separately() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":36,"height":120,"fontSize":20,"lineHeight":24,"padding":0}}]}"#;
    for (text, right, order) in [
        ("a אב 12", 24., &[(0, 0), (1, 0), (4, 1), (2, 1), (6, 1), (7, 2), (8, 2)][..]),
        ("אב a", 20., &[(4, 1), (2, 1), (0, 1), (5, 2)][..]),
    ] {
        let data = format!(r#"{{"s":"{text}"}}"#);
        let mut bytes = [0; 32768];
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
        let field = layout(&screen, 36., 120., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let cells = field.cells();
        assert_eq!(cells.iter().map(|c| (c.start, c.level)).collect::<Vec<_>>(), order);
        let last = cells.last().unwrap();
        assert_eq!(last.right, right);
        assert_eq!(inuit_layout::field_hit(text, cells, 24., 12., last.top), last.start);
    }
}

#[test]
fn up_from_a_hebrew_row_keeps_its_visual_column_after_a_joiner() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    for (spacing, suffix) in [(0., ""), (1.5, "\\t\\t"), (-0.75, "\\t\\t")] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"input","bind":"s","multiline":true,
            "style":{{"width":42,"height":120,"fontSize":20,"lineHeight":24,"letterSpacing":{spacing},"padding":0}}}}]}}"#);
        let data = format!(r#"{{"s":"a\u200d\nאב{suffix}"}}"#);
        let mut bytes = [0; 32768];
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir.as_bytes(), Some(data.as_bytes()), 1., scratch).unwrap();
        let field = layout(&screen, 96., 120., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let text = screen.nodes[1].text;
        for (from, to) in [(7, 4), (9, 0)] {
            let (x, y) = inuit_layout::field_position(text, field.cells(), 24., from);
            assert_eq!(inuit_layout::field_hit(text, field.cells(), 24., x, y - 24.), to);
        }
    }
}

#[test]
fn explicit_breaks_restart_direction_and_keep_empty_rows_selectable() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":36,"height":120,"fontSize":20,"lineHeight":24,"padding":0}}]}"#;
    let data = r#"{"s":"א\n\na\nב\n"}"#;
    let mut bytes = [0; 32768];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 36., 120., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let text = screen.nodes[1].text;
    assert_eq!(field.text.unwrap().lines, 5);
    assert_eq!(field.text.unwrap().glyphs.len(), 3);
    for (row, byte) in [2, 3, 4, 8, 9].into_iter().enumerate() {
        assert_eq!(inuit_layout::field_hit(text, field.cells(), 24., 0., row as f32 * 24.), byte);
    }
}

#[test]
fn multiline_hebrew_reverses_each_row_and_excludes_the_marker() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    for (text, width, starts) in [("אבג", 25, &[2, 0, 4][..]), ("אבגדהוז", 20, &[2, 0][..])] {
        let ir = format!(r#"{{"version":7,"root":[{{"kind":"input","bind":"s","multiline":true,
            "style":{{"width":{width},"height":100,"fontSize":20,"padding":0,"lineClamp":2}}}}]}}"#);
        let mut bytes = [0; 32768];
        let scratch = &mut Scratch::new(&mut bytes);
        let data = format!(r#"{{"s":"{text}"}}"#);
        let screen = read_view_ir(ir.as_bytes(), Some(data.as_bytes()), 1., scratch).unwrap();
        let field = layout(&screen, width as f32, 100., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let cells = field.cells();
        assert_eq!(cells.iter().map(|c| c.start).collect::<Vec<_>>(), starts);
        let laid = field.text.unwrap();
        assert_eq!(inuit_layout::field_hit(text, cells, cells[0].bottom, laid.width, 0.), 0);
        if width == 25 {
            assert_eq!(cells[2].right, laid.width);
            assert_eq!(inuit_layout::field_hit(text, cells, cells[0].bottom, laid.width, cells[2].top), 4);
        } else {
            assert_eq!(laid.glyphs[2].glyph, face.glyph('…'));
            assert_eq!(laid.glyphs[2].x, 0.);
        }
    }
}

#[test]
fn multiline_missing_accent_wraps_with_its_base_without_an_ellipsis_stop() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    assert_eq!(face.glyph('\u{323}'), 0);
    for text in ["a \u{323}b", "xq\u{323}W", "xq\u{200d}\u{323}W", "xq\u{200d}\u{200d}\u{305}W"] {
        let end = text.len() - 1;
        let data = format!(r#"{{"s":"{text}"}}"#);
        for clamp in [0, 2] {
            let ir = format!(r#"{{"version":7,"root":[{{"kind":"input","bind":"s","multiline":true,
                "style":{{"width":18,"height":100,"padding":0,"fontSize":20,"lineHeight":18,"lineClamp":{clamp}}}}}]}}"#);
            let mut bytes = vec![0; 64 * 1024];
            let scratch = &mut Scratch::new(&mut bytes);
            let screen = read_view_ir(ir.as_bytes(), Some(data.as_bytes()), 1., scratch).unwrap();
            let field = layout(&screen, 120., 100., &mut SingleFace(&face), scratch).unwrap().nodes[1];
            let cells = field.cells();
            let line = cells[0].bottom;
            assert_eq!(line, 18.);
            if clamp == 0 {
                assert_eq!(field.text.unwrap().lines, 3);
                assert_eq!((cells[1].start, cells[1].end, cells[1].top), (1, end, line));
                assert_eq!(cells[1].right, (face.advance(face.glyph(text.as_bytes()[1] as char)) + face.advance(0)) * 20.);
                assert_eq!(inuit_layout::field_hit(text, cells, line, 0., 2. * line), end);
            } else {
                assert_eq!(field.text.unwrap().lines, 2);
                assert_eq!(cells.len(), 1);
                assert_eq!(cells[0].end, 1);
            }
        }
    }
}

#[test]
fn plain_field_cells_follow_wrapped_spaces() {
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":6,"height":100,"padding":0,"fontSize":20}}]}"#;
    let mut bytes = vec![0; 256 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(br#"{"s":"  "}"#), 1., scratch).unwrap();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let placed = layout(&screen, 100., 100., &mut SingleFace(&face), scratch).unwrap();
    let field = placed.nodes[1];
    assert_eq!(field.text.unwrap().lines, 2);
    let cells = field.cells();
    assert_eq!(cells.len(), 2);
    assert_eq!(cells[1].top, cells[0].bottom);
    assert_eq!(cells[1].left, 0.);
    assert_eq!(cells[1].right, cells[0].right);
    assert_eq!(inuit_layout::field_hit("  ", cells, cells[0].bottom, 0., cells[1].top), 1);
}
