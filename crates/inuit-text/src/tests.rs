use super::*;
use inuit_core::scratch::Scratch;

const FONT: &[u8] = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");

fn font() -> Face<'static> {
    Face::new(FONT, 0, 400).unwrap()
}

#[test]
fn blank_joiner_slots_interrupt_mark_attachment_without_splitting_emoji() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let mut bytes = [0; 8192];
    for (text, acute) in [("a\u{200d}\u{301}b", 2), ("a\u{200d}\u{200d}\u{301}\u{302}b", 3)] {
        let row = layout(&face, text, 20., 12., &mut Scratch::new(&mut bytes)).unwrap();
        assert_eq!(row.glyphs[1].glyph, face.glyph(' '));
        assert_eq!(row.glyphs[acute].x, row.glyphs[1].x);
    }
    let text = "👩🏽‍❤️‍👩";
    let row = layout(&face, text, 20., 120., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(row.glyphs[4].glyph, face.glyph(' '));
    let cells = plain_cells(&face, text, &Style::plain_text(1.), 120., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].end, text.len());
}

#[test]
fn mixed_inline_wraps_shaped_pairs_with_one_run_of_scratch() {
    let face = font();
    let text = "אב five";
    let (fi, _) = latin_ligature(&face, 'f', 'i', None).unwrap();
    // At 51.5 px only a span boundary inside fi lets the letters fit on one line.
    for (room, end, lines, slots, glyph) in [(200., 7, 1, 6, fi), (51.5, 7, 2, 6, fi), (51.5, 6, 1, 7, face.glyph('f'))] {
        let first = Inline { end, family: Family::Sans, font_size: 16., font_weight: 400,
            axes: FontAxes::default(), letter_spacing: 0., color: Style::plain_text(1.).color, link: None, focused: false };
        let spans = [first, Inline { end: text.len(), ..first }];
        let peak = text.chars().count() * size_of::<Shaped>() + slots * size_of::<Placed>();
        let mut bytes = vec![0; peak];
        let mut scratch = Scratch::new(&mut bytes);
        let layout = plain_spans(&face, &[], text, 16., 0., room, None, 0, &spans, &mut scratch, false).unwrap();
        assert_eq!(layout.lines, lines);
        assert_eq!(layout.glyphs.len(), slots - 1);
        assert_eq!(layout.glyphs[2].glyph, glyph);
        assert_eq!(scratch.used(), peak);
        let mut short = vec![0; peak - 1];
        let error = plain_spans(&face, &[], text, 16., 0., room, None, 0, &spans, &mut Scratch::new(&mut short), false).unwrap_err();
        assert_eq!(error.needed, peak);
    }
}

#[test]
fn clamped_triples_reserve_three_stops_per_glyph() {
    let face = font();
    let mut style = Style::plain_text(1.);
    style.line_clamp = 1;
    for text in ["ffi", "ffl"] {
        let mut bytes = vec![0; 3 * (size_of::<Shaped>() + size_of::<Cell>())];
        let cells = plain_cells(&face, text, &style, 200., &mut Scratch::new(&mut bytes)).unwrap();
        assert_eq!(cells.len(), 3);
        assert!(cells.iter().enumerate().all(|(i, c)| (c.start, c.end, c.glyph_end) == (i, i + 1, 1)));
        assert_eq!(plain_chars(&face, &format!("{text}\u{301}"), &[], true).next().unwrap().1, 1);
    }
}

#[cfg(feature = "shaping")]
#[test]
fn ascii_insertion_points_include_the_end_and_skip_inside_crlf() {
    assert_eq!(shaping::visual_bytes(""), [0]);
    assert_eq!(shaping::visual_bytes("fi\t12"), [0, 1, 2, 3, 4, 5]);
    assert_eq!(shaping::visual_bytes("a\r\nb"), [0, 1, 3, 4]);
}

#[test]
fn paragraph_start_ignores_isolates_and_stops_at_the_first_break() {
    for text in ["123 أب", "\u{2066}a\u{2069}ש", "\u{2067}\u{2068}a\u{2069}b\u{2069}א", "\u{2069}א"] {
        assert!(plain_starts_right(text), "{text:?}");
        assert!(starts_right(text), "{text:?}");
    }
    for text in ["123", "xאב", "123\nא", "\u{2067}א\u{2069}b", "\u{2068}א", "\u{2066}\u{2029}\u{2069}א"] {
        assert!(!plain_starts_right(text), "{text:?}");
        assert!(!starts_right(text), "{text:?}");
    }
}

#[test]
fn plain_directional_controls_keep_byte_stops_without_ink() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let style = Style { font_size: 16., ..Style::plain_text(1.) };
    for ch in "\u{200e}\u{200f}\u{61c}\u{202a}\u{202b}\u{202c}\u{202d}\u{202e}\u{2066}\u{2067}\u{2068}\u{2069}".chars() {
        let mut bytes = [0; 4096];
        let scratch = &mut Scratch::new(&mut bytes);
        let text = ch.to_string();
        let laid = SingleFace(&face).measure_styled(&text, &style, 96., scratch).unwrap();
        let cells = plain_cells(&face, &text, &style, 96., scratch).unwrap();
        let [c] = cells else { panic!("{cells:?}") };
        assert_eq!((c.start, c.end), (0, text.len()));
        assert_eq!((laid.width, c.left, c.right, c.glyph_end, laid.glyphs.len()), (0., 0., 0., 0, 0), "{ch:?}");
    }
}

#[test]
fn plain_directional_controls_preserve_tracking_and_ink_indices() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let text = "\u{2067}A\u{200f}\u{200e}V\u{2069}";
    for line_clamp in [0, 1] {
        let mut bytes = [0; 8192];
        let scratch = &mut Scratch::new(&mut bytes);
        let style = Style { font_size: 16., letter_spacing: 2., line_clamp, ..Style::plain_text(1.) };
        let expected = SingleFace(&face).measure_styled("AV", &style, 96., scratch).unwrap();
        let laid = SingleFace(&face).measure_styled(text, &style, 96., scratch).unwrap();
        assert_eq!(laid, expected);
        let cells = plain_cells(&face, text, &style, 96., scratch).unwrap();
        let [first, a, r, l, v, last] = cells else { panic!("{cells:?}") };
        assert_eq!((a.start, v.start, last.end), (3, 10, 14));
        assert_eq!((a.right, v.left, v.glyph_end), (laid.glyphs[1].x, laid.glyphs[1].x, 2));
        for (cell, x, ink) in [(first, 0., 0), (r, a.right, 1), (l, v.left, 1), (last, laid.width, 2)] {
            assert_eq!((cell.left, cell.right, cell.glyph_end), (x, x, ink));
        }
        #[cfg(not(feature = "shaping"))]
        assert_eq!(laid.pen_before(text, v.start), Some(v.left));
    }
}

#[test]
fn joiners_keep_one_stop_without_advancing_the_pen() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., ..Style::plain_text(1.) };
    for text in ["a\u{200d}b", "f\u{200d}i", "a\u{200d}\u{200d}b", "a\u{200d}\u{200d}\u{200d}b", "é\u{200d}\u{200d}b"] {
        let mut bytes = [0; 8192];
        let cells = plain_cells(&face, text, &style, 24., &mut Scratch::new(&mut bytes)).unwrap();
        assert_eq!(cells.len(), 2);
        assert_eq!((cells[0].end, cells[1].start), (text.len() - 1, text.len() - 1));
        assert_eq!((cells[0].right, cells[1].left, cells[1].top), (12., 12., 0.));
    }
    for text in ["a\u{200d}\na", "a\u{200d}\nאב", "a\u{200d}\u{200d}\na"] {
        let mut bytes = [0; 8192];
        let cells = plain_cells(&face, text, &style, 48., &mut Scratch::new(&mut bytes))
            .expect("joiner rows fit in the test arena");
        let [base, newline, ..] = cells else { panic!("{cells:?}") };
        let lf = text.find('\n').expect("each case has a line feed");
        assert_eq!((base.end, newline.start, newline.end), (lf, lf, lf + 1));
        assert_eq!((base.right, newline.left, newline.right), (12., 12., 12.));
    }
}

#[test]
fn a_joiner_after_a_space_or_hyphen_stays_on_its_row() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., line_height: Some(24.), ..Style::plain_text(1.) };
    for text in ["x-\u{200d}T", "x \u{200d}W"] {
        for (width, left, top) in [(36., 24., 0.), (24., 0., 24.)] {
            let mut bytes = [0; 8192];
            let cells = plain_cells(&face, text, &style, width, &mut Scratch::new(&mut bytes)).unwrap();
            assert_eq!(cells.len(), 3);
            assert_eq!((cells[1].start, cells[1].end, cells[1].right), (1, 5, 24.));
            assert_eq!((cells[2].start, cells[2].left, cells[2].top), (5, left, top));
        }
    }
}

#[test]
fn a_joined_picture_can_have_two_stops_but_no_break_or_tracking_between_them() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., letter_spacing: 2., ..Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    for (text, split, width) in [("👩\u{200d}\u{200d}👧", 10, 20.), ("e\u{200d}👧", 4, 22.)] {
        let mut scratch = Scratch::new(&mut bytes);
        let row = SingleFace(&face).measure_styled(text, &style, 15., &mut scratch).unwrap();
        assert_eq!((row.lines, row.width), (1, width));
        let cells = plain_cells(&face, text, &style, 15., &mut scratch).unwrap();
        assert_eq!(cells.len(), 2);
        assert_eq!((cells[0].end, cells[1].start), (split, split));
        assert_eq!((cells[0].right, cells[1].left, cells[1].right), (width / 2., width / 2., width));
        assert!(cells.iter().all(|c| c.glyph_end == row.glyphs.len()));
    }
}

#[test]
fn a_ligature_across_joiners_wraps_as_one_glyph_with_a_stop_per_letter() {
    let face = font();
    let style = Style { font_size: 20., letter_spacing: 2., line_clamp: 2, ..Style::plain_text(1.) };
    for (text, plain, stops) in [("f\u{200d}\u{200d}i", "fi", &[0, 7, 8][..]),
                                 ("fi\u{200d}", "fi", &[0, 1, 5][..]),
                                 ("f\u{200d}fi\u{200d}\u{200d}", "ffi", &[0, 4, 5, 12][..]),
                                 ("f\u{200d}f\u{200d}\u{200d}i", "ffi", &[0, 4, 11, 12][..])] {
        let mut bytes = [0; 8192];
        let mut scratch = Scratch::new(&mut bytes);
        let expected = layout(&face, plain, 20., 1., &mut scratch).unwrap();
        let actual = SingleFace(&face).measure_styled(text, &style, 1., &mut scratch).unwrap();
        assert_eq!((actual.lines, actual.glyphs.len()), (1, 1));
        assert_eq!(actual.glyphs[0].glyph, expected.glyphs[0].glyph);
        let cells = plain_cells(&face, text, &style, 1., &mut scratch).unwrap();
        assert_eq!(cells.len(), plain.len());
        for (cell, range) in cells.iter().zip(stops.windows(2)) {
            assert_eq!((cell.start, cell.end, cell.glyph_end), (range[0], range[1], 1));
        }
        assert_eq!(cells[0].right, expected.width / plain.len() as f32);
    }
}

#[test]
fn joined_pairs_need_a_matching_second_letter() {
    for word in ["f\u{200d}", "f\u{200d}x", "t\u{200d}i", "af\u{200d}\u{200d}x"] {
        assert!(!has_latin_pair(word));
    }
    for word in ["f\u{200d}j", "at\u{200d}t", "af\u{200d}\u{200d}ib"] {
        assert!(has_latin_pair(word));
    }
}

#[test]
fn a_terminal_non_joiner_does_not_add_a_stop_inside_the_letter() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., ..Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    for text in ["a\u{200c}", "a\u{200c}\u{301}b"] {
        let cells = plain_cells(&face, text, &style, 120., &mut Scratch::new(&mut bytes)).unwrap();
        assert_eq!((cells[0].start, cells[0].end), (0, 4));
        assert_eq!(cells.last().unwrap().end, text.len());
    }
}

#[test]
fn a_partial_ligature_leaves_the_terminal_joiner_on_the_last_letter() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., letter_spacing: -3., ..Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    for text in ["f\u{200d}f\u{200d}l\u{200d}", "f\u{200d}f\u{200d}l\u{200d}\u{200d}"] {
        let cells = plain_cells(&face, text, &style, 24., &mut Scratch::new(&mut bytes)).unwrap();
        assert_eq!(cells.len(), 3);
        assert_eq!((cells[2].start, cells[2].end, cells[2].top), (8, text.len(), 0.));
    }
}

#[cfg(feature = "shaping")]
#[test]
fn embedded_joined_letters_keep_the_next_glyph_and_wrapped_stops() {
    let geist = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let mut bytes = [0; 16384];
    for face in [&geist, &font()] {
        for text in ["of\u{200d}fice", "ff\u{200d}i", "fi\u{200d}tt", "af\u{200d}ib"] {
            assert!(has_latin_pair(text));
            for (room, spacing, clamp) in [(96., 0., 0), (1., 0., 0), (22., -2., 0), (26., 2., 2)] {
                let mut scratch = Scratch::new(&mut bytes);
                let screen = inuit_core::read_view_ir(br#"{"version":7,"root":[]}"#, None, 1., &mut scratch).unwrap();
                let mut node = screen.nodes[0];
                node.text = text;
                node.style = Style { font_size: 20., letter_spacing: spacing, line_clamp: clamp, ..Style::plain_text(1.) };
                let host = shaping::inline(&mut (face, &[][..]), &node, room, &mut scratch).unwrap();
                let guest = SingleFace(face).measure_styled(text, &node.style, room, &mut scratch).unwrap();
                assert_eq!(host.lines, guest.lines);
                assert!((host.width - guest.width).abs() < 0.001);
                // HarfRust leaves an invisible space in the cluster.
                let ink = host.glyphs.iter().filter(|g| g.glyph != face.glyph(' '));
                assert!(ink.eq(guest.glyphs));
                let cells = plain_cells(face, text, &node.style, room, &mut scratch).unwrap();
                assert_eq!(cells.len(), host.cells().len());
                for (a, b) in cells.iter().zip(host.cells()) {
                    assert_eq!((a.start, a.end, a.top), (b.start, b.end, b.top));
                    assert!((a.left - b.left).abs() < 0.001 && (a.right - b.right).abs() < 0.001);
                }
            }
        }
    }
}

#[test]
fn a_gap_between_unligated_letters_keeps_its_stop_without_forcing_a_wrap() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., ..Style::plain_text(1.) };
    for text in ["f\u{200b}i", "t\u{200b}t"] {
        let mut bytes = [0; 8192];
        let cells = plain_cells(&face, text, &style, 24., &mut Scratch::new(&mut bytes)).unwrap();
        let [_, gap, last] = cells else { panic!("{cells:?}") };
        assert_eq!((gap.start, gap.end, gap.left, gap.right), (1, 4, 12., 12.));
        assert_eq!((last.left, last.right, last.top), (12., 24., 0.));
    }
}

#[test]
fn adjacent_zero_width_spaces_keep_individual_stops_and_tracking() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    for spacing in [-2., 0., 2.] {
        let style = Style { font_size: 20., letter_spacing: spacing, ..Style::plain_text(1.) };
        let mut bytes = [0; 8192];
        let text = "a\u{200b}\u{200b}b";
        let cells = plain_cells(&face, text, &style, 48., &mut Scratch::new(&mut bytes)).unwrap();
        let [a, first, second, b] = cells else { panic!("{cells:?}") };
        assert_eq!((first.start, second.start, b.start), (1, 4, 7));
        assert_eq!((a.right, first.right, second.right), (12. + spacing, 12. + 2. * spacing, 12. + 3. * spacing));
        assert_eq!(b.left, second.right);
    }
}

#[test]
fn kerned_gap_rows_keep_each_stop_and_restart_tracking() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., letter_spacing: 2., ..Style::plain_text(1.) };
    let text = format!("A{}V", "\u{200b}".repeat(17));
    let mut bytes = [0; 8192];
    let cells = plain_cells(&face, &text, &style, 9., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(cells.len(), 19);
    for (i, gap) in cells[1..18].iter().enumerate() {
        assert_eq!(gap.start, 1 + 3 * i);
        assert_eq!(gap.top, cells[0].bottom * (1 + i / 3) as f32);
        assert_eq!(gap.left, 2. * (i % 3) as f32);
    }
    assert_eq!(cells[18].top, cells[17].bottom);

    let cells = plain_cells(&face, &text, &style, 23., &mut Scratch::new(&mut bytes)).unwrap();
    let advance = face.advance(face.glyph('A')) * 20.;
    assert_eq!((cells[1].left, cells[2].left, cells[3].left), (advance + 2., advance + 4., advance + 6.));

    let mut bytes = vec![0; 65536];
    for (count, width, lines) in [(6, 7., 4), (253, 15., 44), (254, 15., 34)] {
        let text = format!("A{}\u{301}V", "\u{200b}".repeat(count));
        let laid = SingleFace(&face).measure_styled(&text, &style, width, &mut Scratch::new(&mut bytes)).unwrap();
        assert_eq!(laid.lines, lines);
    }
}

#[test]
fn repeated_joiners_restore_kerning_only_while_the_pair_shares_a_line() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., line_clamp: 2, ..Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    let text = "a\u{200d}\u{200d}b\u{200d}\u{200d}c";
    let a = face.glyph('a');
    let kern = face.kerning(a, face.glyph('b')) * 20.;
    assert!(kern < 0.);
    let tracked = Style { letter_spacing: -3., ..style };
    for marked in ["a\u{200d}\u{301}b", "a\u{200d}\u{200d}\u{300}b"] {
        let cells = plain_cells(&face, marked, &tracked, 24., &mut Scratch::new(&mut bytes)).unwrap();
        assert_eq!(cells[1].left, face.advance(a) * 20. + kern - 3.);
        let wrapped = layout(&face, marked, 20., 15., &mut Scratch::new(&mut bytes)).unwrap();
        assert_eq!(wrapped.lines, 2);
        assert_eq!(wrapped.glyphs[wrapped.glyphs.len() - 2].x, face.advance(a) * 20.);
    }
    let cells = plain_cells(&face, text, &style, 35., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(cells.len(), 3);
    assert_eq!(cells[1].left, face.advance(a) * 20. + kern);
    assert_eq!(cells[2].top, 0.);
    let cells = plain_cells(&face, text, &style, 20., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(cells[0].right, face.advance(a) * 20.);
}

#[test]
fn zero_width_space_keeps_a_stop_and_tracking_without_missing_ink() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let text = "a\u{200b}b";
    assert_eq!(face.glyph('\u{200b}'), 0);
    let a = face.glyph('a');
    let kern = face.kerning(a, face.glyph('b')) * 20.;
    assert!(kern < 0.);
    for spacing in [-2., 0., 2.] {
        let style = Style { font_size: 20., letter_spacing: spacing, ..Style::plain_text(1.) };
        let mut bytes = [0; 8192];
        let scratch = &mut Scratch::new(&mut bytes);
        let laid = SingleFace(&face).measure_styled(text, &style, 120., scratch).unwrap();
        assert_eq!(laid.glyphs[1].glyph, face.glyph(' '));
        let cells = plain_cells(&face, text, &style, 120., scratch).unwrap();
        let left = face.advance(a) * 20. + kern + spacing;
        assert_eq!((cells[1].start, cells[1].end), (1, 4));
        assert_eq!((cells[1].left, cells[1].right, cells[2].left), (left, left + spacing, left + spacing));
        let wrapped = plain_cells(&face, text, &style, 15., scratch).unwrap();
        assert_eq!(wrapped[1].top, if spacing < 0. { 0. } else { wrapped[0].bottom });
        assert_eq!(wrapped[0].right, face.advance(a) * 20. + spacing.min(0.));

        let marked = "a\u{200b}\u{301}b";
        let cells = plain_cells(&face, marked, &style, 120., scratch).unwrap();
        assert_eq!((cells[1].start, cells[2].start, cells[3].start), (1, 4, 6));
        assert_eq!((cells[1].left, cells[2].left, cells[3].left), (left, left + spacing * 0.5, left + spacing));
        let narrow = SingleFace(&face).measure_styled(marked, &style, 15., scratch).unwrap();
        assert_eq!(narrow.glyphs[1].glyph, face.glyph(' '));
        assert_eq!(narrow.lines, 2);
        let wide = SingleFace(&face).measure_styled(marked, &style, 96., scratch).unwrap();
        assert!((wide.glyphs[2].x - (3.94 + spacing)).abs() < 0.001);
    }
    let style = Style { font_size: 20., letter_spacing: 2., line_clamp: 2, ..Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    let clamped = SingleFace(&face).measure_styled("a\u{200b}\u{301}\u{302}b", &style, 12., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(clamped.glyphs.len(), 2);
    assert_eq!(clamped.glyphs[1].glyph, face.glyph('…'));
}

#[test]
fn accents_across_gaps_use_the_script_of_the_wrapped_row() {
    // Instrument Sans shares its mark lookups between DFLT and latn.
    // Remove only DFLT's default language to distinguish the two paths.
    let mut latin_only = FONT.to_vec();
    let gpos = font().face.raw_face().table_records.into_iter()
        .find(|r| r.tag == ttf_parser::Tag::from_bytes(b"GPOS")).unwrap();
    let table = &mut latin_only[gpos.offset as usize..];
    let offset = |i| usize::from(u16::from_be_bytes([table[i], table[i + 1]]));
    let scripts = offset(4);
    assert_eq!(&table[scripts + 2..scripts + 6], b"DFLT");
    let default = scripts + offset(scripts + 6);
    table[default..default + 2].fill(0);
    for (data, stacked) in [(FONT, true), (latin_only.as_slice(), false)] {
        let face = Face::new(data, 0, 400).unwrap();
        let mut bytes = [0; 8192];
        let style = Style { font_size: 20., ..Style::plain_text(1.) };
        let leading = "\u{200b}\u{301}\u{200b}\u{301}b";
        let wrapped = "a\u{200b}\u{301}\u{200b}\u{301}b";
        let digit = "a\n\u{200b}\u{301}\u{200b}\u{301}1\u{200b}\u{301}\u{200b}\u{301}b";
        for (text, width, lines, first, attach) in [
            (wrapped, 8., 3, 2, stacked), (leading, 8., 2, 1, true), (leading, 96., 1, 1, true),
            ("b\t\u{200b}\u{301}\u{200b}\u{301}", 96., 1, 2, stacked),
            ("a\n\u{200b}\u{301}\u{200b}\u{301}ffi", 13., 3, 2, true),
            ("\u{200b}\u{301}\u{200b}\u{301}1", 96., 1, 1, stacked),
            ("\u{200b}\u{301}\u{200b}\u{301}!", 8., 1, 1, stacked),
            (digit, 13., 3, 2, stacked), (digit, 13., 3, 7, true),
        ] {
            let row = SingleFace(&face).measure_styled(text, &style, width, &mut Scratch::new(&mut bytes)).unwrap();
            assert_eq!(row.lines, lines);
            let rise = row.glyphs[first].baseline - row.glyphs[first + 2].baseline;
            assert!((rise - if attach { 4.6 } else { 0. }).abs() < 0.001, "width {width}: {rise}");
        }
    }
}

#[test]
fn separated_gaps_restore_the_pair_before_an_ellipsis_only_row() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let text = "A\u{200b}V\u{200b}A";
    let a = face.glyph('A');
    let v = face.glyph('V');
    for spacing in [-2., 0., 2.] {
        let style = Style { font_size: 20., letter_spacing: spacing, line_clamp: 2, ..Style::plain_text(1.) };
        let mut bytes = [0; 8192];
        let scratch = &mut Scratch::new(&mut bytes);
        let wide = plain_cells(&face, text, &style, 120., scratch).unwrap();
        for (i, first, second) in [(0, a, v), (2, v, a)] {
            let advance = face.advance(first) * 20. + face.kerning(first, second) * 20.;
            assert_eq!(wide[i + 1].left, wide[i].left + advance + spacing);
            assert_eq!(wide[i + 2].left, wide[i + 1].left + spacing);
        }
        let narrow = plain_cells(&face, text, &style, 20., scratch).unwrap();
        let [letter, gap] = narrow else { panic!("{narrow:?}") };
        assert_eq!(letter.right, face.advance(a) * 20. + spacing);
        assert_eq!((gap.left, gap.right, gap.end), (letter.right, letter.right, 4));
    }

    // Here the gap itself moves to the marker row. Keep its tracking only.
    let style = Style { font_size: 20., letter_spacing: 2., line_clamp: 2, ..Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    let cells = plain_cells(&face, "W\u{200b}a\u{200b}V", &style, 25., &mut Scratch::new(&mut bytes)).unwrap();
    let [letter, gap] = cells else { panic!("{cells:?}") };
    assert_eq!((gap.top, gap.left, gap.right), (letter.bottom, 0., style.letter_spacing));
}

#[test]
fn plain_directional_controls_follow_line_breaks_without_moving_marks() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., line_height: Some(24.), ..Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    let scratch = &mut Scratch::new(&mut bytes);
    let text = "x\n\u{2068}q\u{301}\u{2069}z";
    let laid = SingleFace(&face).measure_styled(text, &style, 12., scratch).unwrap();
    let expected = SingleFace(&face).measure_styled("x\nq\u{301}z", &style, 12., scratch).unwrap();
    assert_eq!(laid, expected);
    let cells = plain_cells(&face, text, &style, 12., scratch).unwrap();
    let [_, _, open, _, _, close, z] = cells else { panic!("{cells:?}") };
    assert_eq!((open.top, open.left, open.right, open.glyph_end), (24., 0., 0., 1));
    assert_eq!((close.top, close.left, close.right, close.glyph_end), (24., 12., 12., 3));
    assert_eq!((z.top, z.left, z.start, z.glyph_end), (48., 0., 11, 4));
}

#[test]
fn a_marked_space_wraps_as_one_grapheme_instead_of_a_separator() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., line_height: Some(24.), ..Style::plain_text(1.) };
    let mut bytes = [0; 8192];
    let text = "x \u{301}W";
    for (width, row) in [(1., 24.), (12., 24.), (24., 0.)] {
        let scratch = &mut Scratch::new(&mut bytes);
        let cells = plain_cells(&face, text, &style, width, scratch).unwrap();
        let [x, space, mark, w] = cells else { panic!("{cells:?}") };
        assert_eq!((x.top, space.top, mark.top, w.top), (0., row, row, row + 24.));
        let laid = SingleFace(&face).measure_styled(text, &style, width, scratch).unwrap();
        assert_eq!(laid.min_width, 36.);
        assert_eq!(laid.glyphs.len(), 3);
    }
}

#[test]
fn plain_marks_follow_the_wrapped_base_without_moving_the_pen() {
    let mono = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let face = Face::new(mono, 0, 400).unwrap();
    let mut bytes = [0; 8192];
    let mut scratch = Scratch::new(&mut bytes);
    // Geist Mono's 1000-unit em: acute (258,530) meets q (300,530);
    // dieresis (300,530) meets Q (300,710). Font y increases upwards.
    for (text, dx, dy) in [("abcq\u{301}z", 0.84, 0.), ("abcQ\u{308}z", 0., -3.6)] {
        let laid = SingleFace(&face).measure_styled(text, &Style { font_size: 20., ..Style::plain_text(1.) }, 36., &mut scratch).unwrap();
        let [_, _, _, base, mark, next] = laid.glyphs else { panic!("{:?}", laid.glyphs) };
        assert_eq!((laid.lines, base.x, next.x), (2, 0., 12.));
        assert!((mark.x - base.x - dx).abs() < 0.001, "{mark:?}");
        assert!((mark.baseline - base.baseline - dy).abs() < 0.001, "{mark:?}");
    }
}

#[test]
fn marks_use_the_first_matching_subtable_in_the_last_matching_lookup() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let gpos = face.face.raw_face().table_records.into_iter()
        .find(|r| r.tag == ttf_parser::Tag::from_bytes(b"GPOS")).unwrap();
    let subtable = |x| [
        1, 12, 18, 1, 24, 36, // MarkBasePos format 1
        1, 1, face.glyph('\u{301}'), 1, 1, face.glyph('q'),
        1, 0, 6, 1, 0, 0, // mark at (0, 0)
        1, 4, 1, x, 0, // base at (x, 0)
    ];
    for (count, first, second, expected) in [(1, 0, 1, 2.), (2, 0, 1, 6.), (2, 1, 0, 6.)] {
        let mut words = vec![
            1, 0, 10, 30, 46, // GPOS header
            1, 0x6c61, 0x746e, 8, 4, 0, 0, 0xffff, 1, 0, // latn
            1, 0x6d61, 0x726b, 8, 0, count, first, second, // mark feature
            2, 6, 108, 4, 0, 2, 10, 56, // lookup 0, two subtables
        ];
        words.extend(subtable(100));
        words.extend(subtable(200));
        words.extend([4, 0, 2, 10, 56]);
        words.extend(subtable(300));
        words.extend(subtable(400));
        let mut data = font.to_vec();
        for (word, slot) in words.into_iter().zip(data[gpos.offset as usize..].chunks_exact_mut(2)) {
            slot.copy_from_slice(&word.to_be_bytes());
        }
        let reader = Face::new(&data, 0, 400).unwrap();
        let mut bytes = [0; 4096];
        let laid = reader.layout_spaced(&[], "q\u{301}", 20., 0., 100., &mut Scratch::new(&mut bytes)).unwrap();
        let [base, mark] = laid.glyphs else { panic!("{:?}", laid.glyphs) };
        assert!((mark.x - base.x - expected).abs() < 0.001, "{count} lookups: {mark:?}");
    }
}

#[test]
fn fields_recognize_compositions_outside_plain_shaping() {
    let face = font();
    // Instrument Sans has both À and Ẁ. Only À belongs to plain shaping.
    assert_ne!(face.glyph('Ẁ'), 0);
    assert_eq!(face.composed_pair('W', '\u{300}'), None);
    assert!(!field_pair_supported(Some(&face), 'W', '\u{300}'));
    assert_eq!(face.composed_pair('A', '\u{300}'), Some('À'));
    assert!(field_pair_supported(Some(&face), 'A', '\u{300}'));
    assert!(field_pair_supported(Some(&face), 'q', '\u{300}'));
}

#[test]
fn plain_composes_at_original_byte_offsets_with_or_without_the_mark_glyph() {
    // Limit the font's format 6 cmap to Latin-1, like a guest font subset.
    let original = font();
    let mut bytes = FONT.to_vec();
    let cmap = original.face.raw_face().table_records.into_iter()
        .find(|r| r.tag == ttf_parser::Tag::from_bytes(b"cmap")).unwrap();
    let table = &mut bytes[cmap.offset as usize..];
    let header = [0, 1, 3, 1, 0, 12, 6, 522, 0, 0, 256];
    for (out, value) in table.chunks_exact_mut(2).zip(header.into_iter().chain((0..=255u8).map(|c| original.glyph(c.into())))) {
        out.copy_from_slice(&value.to_be_bytes());
    }
    let face = Face::new(&bytes, 0, 400).unwrap();
    assert_eq!(face.glyph('\u{301}'), 0);
    assert_ne!(original.glyph('\u{301}'), 0);
    // Ā is outside the subset. Keep A in the primary face and fall back for the mark.
    let mut storage = [0; 4096];
    let laid = plain_lines(&face, core::slice::from_ref(&original), "A\u{304}", 16., 0., 96., None, 0,
        &mut Scratch::new(&mut storage)).unwrap();
    let [base, mark] = laid.glyphs else { panic!("{:?}", laid.glyphs) };
    assert_eq!((base.glyph, base.fallback), (face.glyph('A'), 0));
    assert_eq!((mark.glyph, mark.fallback), (original.glyph('\u{304}'), 1));
    for face in [original, face] {
        check_composed_offsets(face);
    }
}

fn check_composed_offsets(face: Face<'_>) {
    assert_ne!(face.glyph('é'), 0);
    let text = "aae\u{301}b";
    let style = Style { font_size: 16., letter_spacing: 1., ..Style::plain_text(1.) };
    let mut bytes = [0; 4096];
    let mut scratch = Scratch::new(&mut bytes);
    let expected = SingleFace(&face).measure_styled("aaéb", &style, 23., &mut scratch).unwrap();
    let laid = SingleFace(&face).measure_styled(text, &style, 23., &mut scratch).unwrap();
    assert_eq!(laid.lines, 2);
    assert_eq!(laid, expected);
    assert_eq!(laid.pen_before(text, 5), None);
    for line_clamp in [0, 2] {
        let cells = plain_cells(&face, text, &Style { line_clamp, ..style }, 23., &mut scratch).unwrap();
        assert_eq!(cells.len(), 4);
        assert_eq!((cells[2].start, cells[2].end, cells[2].glyph_end), (2, 5, 3));
        assert_eq!((cells[3].start, cells[3].end, cells[3].left), (5, 6, laid.glyphs[3].x));
    }
}

#[test]
fn missing_nonspacing_marks_do_not_advance_field_cells() {
    let face = font();
    let style = Style { font_size: 16., ..Style::plain_text(1.) };
    assert_eq!(face.glyph('\u{350}'), 0);
    let mut bytes = [0; 8192];
    let mut scratch = Scratch::new(&mut bytes);
    let x = face.advance(face.glyph('x')) * style.font_size;
    for (text, width) in [("\u{350}", 0.), ("x\u{350}", x), ("你", face.advance(0) * style.font_size)] {
        let laid = SingleFace(&face).measure_styled(text, &style, 96., &mut scratch).unwrap();
        let cells = plain_cells(&face, text, &style, 96., &mut scratch).unwrap();
        assert_eq!(laid.width, width, "{text:?}");
        assert_eq!(cells.last().unwrap().right, width, "{text:?}");
    }
}

#[cfg(feature = "shaping")]
#[test]
fn plain_stacks_match_shaped_ink() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    for (text, room) in [
        ("e\u{301}\u{300}\u{308}z", 100.),
        ("q\u{301}\u{300}\u{308}z", 100.),
        ("q\u{301}\u{300}", 8.), // The base alone exceeds the available width.
        ("abcq\u{323}\u{323}z", 36.),
        ("q\u{308}\u{301}z", 100.), // No stack anchor: use q again.
        ("q\u{323}\u{301}z", 100.),
        ("!\u{301}\u{300}", 100.), // No base anchor: stack from the pen.
    ] {
        let mut a = [0; 8192];
        let mut b = [0; 8192];
        let guest = plain_lines(&face, &[], text, 20., 0., room, None, 0, &mut Scratch::new(&mut a)).unwrap();
        let host = layout(&face, text, 20., room, &mut Scratch::new(&mut b)).unwrap();
        assert_eq!(guest.lines, host.lines, "{text:?}");
        assert!((guest.width - host.width).abs() < 0.001, "{text:?}");
        assert_eq!(guest.glyphs.len(), host.glyphs.len(), "{text:?}");
        for (actual, expected) in guest.glyphs.iter().zip(host.glyphs) {
            assert_eq!(actual.glyph, expected.glyph, "{text:?}");
            assert!((actual.x - expected.x).abs() < 0.001 && (actual.baseline - expected.baseline).abs() < 0.001,
                "{text:?}: {actual:?} != {expected:?}");
        }
    }
}

#[test]
fn plain_marks_stack_from_the_last_origin_and_stop_at_a_newline() {
    let face = Face::new(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"), 0, 400).unwrap();
    let mut bytes = [0; 8192];
    let text = "q\u{301}\u{300}\n\u{300}z";
    let laid = plain_lines(&face, &[], text, 20., 0., 100., None, 0, &mut Scratch::new(&mut bytes)).unwrap();
    let [base, acute, grave, lone, next] = laid.glyphs else { panic!("{:?}", laid.glyphs) };
    assert!((grave.x - acute.x + 1.64).abs() < 0.001);
    assert!((grave.baseline - base.baseline + 4.).abs() < 0.001);
    assert_eq!((lone.x, lone.baseline), (next.x, next.baseline));
}

#[test]
fn the_last_field_stop_includes_tracking_before_the_ellipsis() {
    let face = Face::new(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
    let style = Style { font_size: 20., line_clamp: 2, letter_spacing: 2., ..Style::plain_text(1.) };
    let mut bytes = [0; 4096];
    let cells = plain_cells(&face, "x/\u{301}W", &style, 23., &mut Scratch::new(&mut bytes)).unwrap();
    let last = cells.last().unwrap();
    assert_eq!(last.end, 4);
    assert_eq!(last.right, face.advance(face.glyph('/')) * style.font_size + style.letter_spacing);
}

#[test]
fn a_hidden_row_cannot_kern_the_last_visible_field_cell() {
    let face = font();
    let style = Style { font_size: 20., line_clamp: 2, ..Style::plain_text(1.) };
    let mut bytes = [0; 4096];
    let cells = plain_cells(&face, "x-\u{301}W", &style, 10., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].right, face.advance(face.glyph('x')) * style.font_size);
}

#[test]
fn wrapping_before_a_joined_hyphen_restores_the_selection_edge() {
    let face = font();
    let style = Style { font_size: 20., ..Style::plain_text(1.) };
    let mut bytes = [0; 4096];
    let cells = plain_cells(&face, "x-\u{200d}T", &style, 12., &mut Scratch::new(&mut bytes)).unwrap();
    assert!(cells[1].top > cells[0].top);
    assert_eq!(cells[0].right, face.advance(face.glyph('x')) * style.font_size);
}

#[test]
fn leading_spaces_keep_tracking_when_even_the_marker_is_hidden() {
    let face = font();
    let style = Style { font_size: 20., line_clamp: 1, letter_spacing: 2., ..Style::plain_text(1.) };
    let mut bytes = [0; 4096];
    let cells = plain_cells(&face, " \u{200d}W", &style, 9., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(cells.len(), 1);
    assert_eq!(cells[0].right, face.advance(face.glyph(' ')) * style.font_size + style.letter_spacing);
    assert!(plain_cells(&face, " \u{200d}W", &style, 17., &mut Scratch::new(&mut bytes)).unwrap().is_empty());
}

#[test]
fn plain_cells_fit_a_compact_replay_and_clamping_keeps_only_visible_cells() {
    let face = font();
    let text = "Café\tword/word e\u{301}\n".repeat(128);
    let style = Style { font_size: 16., letter_spacing: 0.5, ..Style::plain_text(1.) };
    let count = text.chars().count();
    let mut bytes = vec![0xa5; (size_of::<Cell>() + 12) * count];
    let cells = plain_cells(&face, &text, &style, 80., &mut Scratch::new(&mut bytes)).unwrap();
    assert_eq!(cells.len(), "Café\tword/word é\n".chars().count() * 128);
    // A clamp beyond the last line takes the visible-only path with no truncation.
    let mut reference = vec![0; 256 * 1024];
    let unclipped = Style { line_clamp: u32::MAX, ..style };
    assert_eq!(cells, plain_cells(&face, &text, &unclipped, 80., &mut Scratch::new(&mut reference)).unwrap());

    let mut short = vec![0; size_of::<Shaped>() * count + size_of::<Cell>() * 24];
    let clamped = Style { line_clamp: 1, ..style };
    let first = plain_cells(&face, &text, &clamped, 80., &mut Scratch::new(&mut short)).unwrap();
    assert!(!first.is_empty() && first.iter().all(|c| c.top == 0.));
}

#[test]
fn width_and_weight_select_the_same_instance_for_measurement_and_masks() {
    let face = font();
    let axes = FontAxes { width: Some(75 << 16), ..FontAxes::default() };
    let narrow = face.varied(700, axes).unwrap();
    let bold = Face::new(FONT, 0, 700).unwrap();
    let glyph = face.glyph('M');
    assert!(narrow.advance(glyph) < bold.advance(glyph));
    assert!(narrow.varied(700, axes).is_none());
    let restored = narrow.varied(700, FontAxes::default()).unwrap();
    assert_eq!(restored.advance(glyph), bold.advance(glyph));
    assert!(narrow.advance(glyph) < restored.advance(glyph));
    let mut buffer = vec![0; 256 * 1024];
    let mut scratch = Scratch::new(&mut buffer);
    let style = Style { axes, font_size: 48., font_weight: 700, ..Style::plain_text(1.) };
    let measured = SingleFace(&face).measure_styled("M", &style, 100., &mut scratch).unwrap();
    let laid = layout(&narrow, "M", 48., 100., &mut scratch).unwrap();
    assert!((measured.width - narrow.advance(glyph) * 48.).abs() < 0.01);
    assert!((laid.width - measured.width).abs() < 0.06);
    let mut masks = ScratchMasks::new(&face, &mut scratch).unwrap();
    let regular = masks.mask(glyph, 48., 400, style.family, &mut scratch).unwrap();
    let heavy = masks.mask(glyph, 48., 700, style.family, &mut scratch).unwrap();
    let mut condensed = || masks.variable_mask(&laid.glyphs[0], 48., 700, style.family, axes, &mut scratch).unwrap();
    assert_ne!(regular.page, heavy.page);
    let first = condensed();
    assert!(first.width < heavy.width);
    assert_eq!(condensed(), first);
    assert_eq!(masks.pages().len(), 3);

    // A mask requested without a width axis must drop the source's width.
    let mut reset = ScratchMasks::new(&narrow, &mut scratch).unwrap();
    let normal = reset.mask(glyph, 48., 700, style.family, &mut scratch).unwrap();
    assert_eq!(normal.width, heavy.width);
    assert_eq!(reset.pages()[normal.page as usize].pixels, masks.pages()[heavy.page as usize].pixels);
}

#[test]
fn tracking_changes_wrapping_and_cells_without_a_gap_at_line_end() {
    let face = font();
    let mut bytes = [0; 8192];
    let mut scratch = Scratch::new(&mut bytes);
    let normal = layout(&face, "MM", 16., 100., &mut scratch).unwrap();
    let tracked = face.layout_spaced(&[], "MM", 16., 3., normal.width, &mut scratch).unwrap();
    assert_eq!(tracked.lines, 2);
    assert!((tracked.min_width - normal.width - 3.).abs() < 0.01);
    assert!((tracked.width - normal.width / 2.).abs() < 0.01);
    let style = Style { font_size: 16., letter_spacing: -1.5, ..Style::plain_text(1.) };
    let plain = SingleFace(&face).measure_styled("MM\nM", &style, 100., &mut scratch).unwrap();
    let cells = plain_cells(&face, "MM\nM", &style, 100., &mut scratch).unwrap();
    assert!((plain.width - normal.width + 1.5).abs() < 0.01);
    assert_eq!(cells[0].right, plain.glyphs[1].x);
    assert_eq!(cells[2].left, plain.width);
    let marked = "M\u{301}M";
    let untracked = SingleFace(&face).measure(marked, 16., 400, style.family, 100., &mut scratch).unwrap();
    let tracked = SingleFace(&face).measure_styled(marked, &style, 100., &mut scratch).unwrap();
    assert!((tracked.width - untracked.width + 1.5).abs() < 0.01);
}

#[test]
fn inline_boundaries_inside_a_stack_keep_the_same_glyphs() {
    let face = font();
    assert_ne!(face.glyph('ą'), 0);
    let text = "a\u{301}\u{328}b";
    for end in [1, 3, 5] {
        let first = Inline { end, family: Family::Sans, font_size: 16., font_weight: 400,
            axes: FontAxes::default(), letter_spacing: 0., color: Style::plain_text(1.).color, link: None, focused: false };
        let spans = [first, Inline { end: text.len(), ..first }];
        let mut bytes = [0; 4096];
        let layout = plain_spans(&face, &[], text, 16., 0., 96., None, 0, &spans, &mut Scratch::new(&mut bytes), false).unwrap();
        let glyphs: Vec<_> = layout.glyphs.iter().map(|g| g.glyph).collect();
        assert_eq!(glyphs, [face.glyph('ą'), face.glyph('\u{301}'), face.glyph('b')], "split at {end}");
    }
}

#[cfg(feature = "shaping")]
#[test]
fn inline_tracking_and_input_stops_keep_combining_marks_with_their_base() {
    use inuit_core::tree::Inline;
    let face = font();
    let mut bytes = vec![0; 65536];
    let mut scratch = Scratch::new(&mut bytes);
    let screen = inuit_core::read_view_ir(br#"{"version":7,"root":[]}"#, None, 1., &mut scratch).unwrap();
    let mut node = screen.nodes[0];
    node.text = "M\u{301}MM";
    let first = Inline { end: 1, family: Family::Sans, font_size: 16., font_weight: 400,
        axes: FontAxes::default(), letter_spacing: 3., color: node.style.color, link: None, focused: false };
    let spans = [first, Inline { end: node.text.len(), letter_spacing: -1., ..first }];
    node.inline = &spans;
    let runs = shape(&face, &[], node.text, 16.);
    let stops = shaping::stops_spaced(node.text, &runs, 3.);
    let laid = shaping::inline(&mut (&face, &[][..]), &node, 100., &mut scratch).unwrap();
    assert_eq!(laid.cells().len(), 3);
    assert_eq!(stops.len(), 4);
    assert_eq!(laid.cells()[0].end, 3);
    assert_eq!(laid.cells()[1].left, stops[1].x);
    assert!((laid.width - stops[3].x + 4.).abs() < 0.01);
}

#[test]
fn a_font_without_an_ellipsis_reserves_three_dots() {
    let original = font();
    let dot = original.glyph('.');
    let mut bytes = FONT.to_vec();
    let cmap = original.face.raw_face().table_records.into_iter()
        .find(|r| r.tag == ttf_parser::Tag::from_bytes(b"cmap")).unwrap();
    // A format 6 Unicode map with only the period from the original face.
    let table = &mut bytes[cmap.offset as usize..];
    for (out, value) in table.chunks_exact_mut(2).zip([0, 1, 3, 1, 0, 12, 6, 12, 0, 46, 1, dot]) {
        out.copy_from_slice(&value.to_be_bytes());
    }
    let face = Face::new(&bytes, 0, 400).unwrap();
    assert_eq!((face.glyph('…'), face.glyph('.')), (0, dot));
    let mut buffer = [0; 4096];
    let mut scratch = Scratch::new(&mut buffer);
    let dots = layout(&face, "...", 16., f32::INFINITY, &mut scratch).unwrap();
    let style = Style { line_clamp: 1, font_size: 16., ..Style::plain_text(1.) };
    let cut = layout_styled(&face, &[], "\n.", &style, dots.width, &mut scratch).unwrap();
    assert_eq!(cut.lines, 1);
    assert_eq!(cut.glyphs, dots.glyphs);
    assert!((cut.width - dots.width).abs() < 0.01);
}

#[test]
fn metrics_come_from_the_font() {
    let face = font();
    assert!(face.glyph('A') > 0 && face.glyph('\u{1}') == 0);
    let advance = face.advance(face.glyph('A'));
    assert!((advance - 0.728).abs() < 0.001, "{advance}");
    assert!((face.ascent() - 0.970).abs() < 0.001);
    assert!((face.descent() + 0.250).abs() < 0.001);
    assert!((face.line_height() - 1.220).abs() < 0.001);
}

#[test]
fn text_keeps_to_its_width_and_breaks_inside_a_long_word() {
    let face = font();
    let mut buffer = [0u8; 8192];
    let mut scratch = Scratch::new(&mut buffer);
    let one = layout(&face, "aaa bbb", 20.0, f32::INFINITY, &mut scratch).unwrap();
    assert_eq!((one.lines, one.glyphs.len()), (1, 6));
    let two = layout(&face, "aaa bbb", 20.0, one.width - 1.0, &mut scratch).unwrap();
    assert_eq!(two.lines, 2);
    assert!(two.glyphs.iter().take(3).all(|g| g.baseline < 20.0));
    assert!(two.glyphs.iter().skip(3).all(|g| g.baseline > 20.0));
    let long = layout(&face, "aaaaaaaaaaaaaaaaaaaa", 20.0, 60.0, &mut scratch).unwrap();
    assert!(long.width <= 60.0 + 14.0, "{}", long.width);
    assert_eq!(long.lines, 4);
}

#[test]
fn a_word_that_moves_to_the_next_line_leaves_the_width_of_the_line_it_left() {
    let face = font();
    let mut buffer = [0u8; 8192];
    let mut scratch = Scratch::new(&mut buffer);
    // Two words with two spaces between them. The last one is wider than
    // the room left on the first line, so it moves to the second.
    let whole = layout(&face, "aaaa  bb", 20.0, f32::INFINITY, &mut scratch).unwrap();
    let wrapped = layout(&face, "aaaa  bb", 20.0, whole.width - 1.0, &mut scratch).unwrap();
    let first = layout(&face, "aaaa", 20.0, f32::INFINITY, &mut scratch).unwrap();
    assert_eq!(wrapped.lines, 2);
    assert!((wrapped.width - first.width).abs() < 0.001, "{}", wrapped.width);
}

#[test]
fn a_space_moves_the_pen_by_the_width_of_the_space_glyph() {
    let face = font();
    let mut buffer = [0u8; 8192];
    let mut scratch = Scratch::new(&mut buffer);
    // In Instrument Sans a space is 200 units of a thousand.
    let space = layout(&face, "n n", 100.0, f32::INFINITY, &mut scratch).unwrap().width
        - 2.0 * layout(&face, "n", 100.0, f32::INFINITY, &mut scratch).unwrap().width;
    assert!((space - 20.0).abs() < 0.01, "a space moves {space}");
}

#[test]
fn a_long_word_breaks_after_its_marks() {
    let face = font();
    let mut buffer = [0u8; 8192];
    let mut scratch = Scratch::new(&mut buffer);
    // The line is 700 wide. The text is broken after its second quote, so
    // the identifier, with the quote that closes it, starts a line of its own.
    let laid = layout(&face, "\"id\":\"abcdefghij\"", 100.0, 700.0, &mut scratch).unwrap();
    let second: Vec<f32> = laid.glyphs.iter().filter(|g| g.baseline > 100.0).map(|g| g.x).collect();
    assert_eq!(laid.lines, 2, "{:?}", laid.glyphs);
    assert_eq!(second.first(), Some(&0.0));
    assert_eq!(second.len(), 11, "{second:?}");
}

#[test]
fn a_glyph_has_ink_inside_its_box_and_none_outside() {
    let face = font();
    let mut buffer = [0u8; 16 * 1024];
    let mut scratch = Scratch::new(&mut buffer);
    let outline = raster::outline(&face, face.glyph('A'), 40.0, &mut scratch).unwrap();
    let mask = raster::rasterize(&outline, &mut scratch).unwrap();
    assert!(mask.width > 20 && mask.height > 25, "{} by {}", mask.width, mask.height);
    let ink: u32 = mask.pixels.iter().map(|p| u32::from(*p)).sum();
    assert!(ink > 45_000 && ink < 80_000, "ink {ink}");
    // The top-left pixel of an A is outside the glyph.
    assert_eq!(mask.pixels[0], 0);
}

#[test]
fn an_outline_reports_the_room_its_segments_needed() {
    let face = font();
    for held in [0, 4096] {
        // The outline starts with room for 32 segments, which does not
        // hold an O. Its 33rd segment needs a block of 64, after whatever
        // the arena held before the outline.
        let mut buffer = [0u8; 4096 + 512 + 600];
        let mut scratch = Scratch::new(&mut buffer[..held + 512 + 600]);
        scratch.alloc(held, 1).unwrap();
        let error = raster::outline(&face, face.glyph('O'), 40.0, &mut scratch).unwrap_err();
        assert_eq!(error.needed, held + (32 + 64) * core::mem::size_of::<raster::Segment>(), "{held} bytes were held before the outline");
    }
}

#[test]
#[cfg(feature = "atlas")]
fn an_atlas_keeps_each_mask_once() {
    let face = font();
    let mut buffer = [0u8; 16 * 1024];
    let mut scratch = Scratch::new(&mut buffer);
    let mut atlas = atlas::Atlas::new(FONT, 0, 128);
    let first = atlas.mask(face.glyph('A'), 20.0, 400, Family::Sans, &mut scratch).unwrap();
    let again = atlas.mask(face.glyph('A'), 20.0, 400, Family::Sans, &mut scratch).unwrap();
    assert_eq!(first, again);
}

#[cfg(target_has_atomic = "64")]
#[test]
fn a_remembered_pair_keeps_its_place_until_its_set_is_full() {
    let remembered = Remembered::new();
    // Five pairs whose numbers fall in one set, and one in another set.
    let set = Remembered::set(1);
    let keys: Vec<u32> = (1u32..).filter(|key| Remembered::set(*key) == set).take(WAYS + 1).collect();
    let elsewhere = (1u32..).find(|key| Remembered::set(*key) != set).unwrap();
    for (at, key) in keys.iter().enumerate() {
        remembered.keep(*key, at as i32);
    }
    remembered.keep(elsewhere, 99);
    // The set holds four pairs. The fifth took the place of the first.
    assert_eq!(remembered.get(keys[0]), None);
    for (at, key) in keys[1..].iter().enumerate() {
        assert_eq!(remembered.get(*key), Some(at as i32 + 1));
    }
    // A pair in another set is left alone, and a pair never kept is not found.
    assert_eq!(remembered.get(elsewhere), Some(99));
    let absent = (1u32..).find(|key| !keys.contains(key) && *key != elsewhere).unwrap();
    assert_eq!(remembered.get(absent), None);
}

#[test]
fn a_face_can_be_read_from_several_threads() {
    // A host may keep a face and lend it to another thread, as it could
    // before a face remembered the pairs it had read.
    fn shared<T: Sync>() {}
    shared::<Face<'_>>();
    fn moved<T: Send>() {}
    moved::<Face<'_>>();

    // Force concurrent evictions of AV by pairs with a different advance.
    let face = font();
    let a = face.glyph('A');
    let v = face.glyph('V');
    let set = |l: u16, r: u16| Remembered::set(u32::from(l) << 16 | u32::from(r));
    let av = face.kerning(a, v);
    assert_ne!(av, 0.);
    let n = face.face.number_of_glyphs();
    let others: Vec<_> = (1..n).flat_map(|l| (1..n).map(move |r| (l, r)))
        .filter(|&(l, r)| set(l, r) == set(a, v) && face.kerning(l, r) == 0.).take(WAYS).collect();
    assert_eq!(others.len(), WAYS);
    std::thread::scope(|scope| {
        scope.spawn(|| {
            for _ in 0..10_000 { assert_eq!(face.kerning(a, v), av); }
        });
        for _ in 0..10_000 {
            for &(l, r) in &others { assert_eq!(face.kerning(l, r), 0.); }
        }
    });
}

#[test]
fn the_pen_before_a_glyph_is_where_that_glyph_starts() {
    let face = font();
    let mut buffer = [0u8; 8192];
    let mut scratch = Scratch::new(&mut buffer);
    let (a, v) = (layout(&face, "A", 100.0, f32::INFINITY, &mut scratch).unwrap().width, layout(&face, "AV", 100.0, f32::INFINITY, &mut scratch).unwrap());
    // V is kerned towards A, so its glyph does not start one A after the left.
    assert!(v.glyphs[1].x < a - 1.0, "V starts at {}, A alone is {a}", v.glyphs[1].x);
    assert_eq!(v.pen_before("AV", 1), Some(v.glyphs[1].x));
    assert_eq!(v.pen_before("AV", 0), Some(0.0));
    assert_eq!(v.pen_before("AV", 2), None, "the end of the text has no glyph");
    let spaced = layout(&face, "A V", 100.0, f32::INFINITY, &mut scratch).unwrap();
    assert_eq!(spaced.pen_before("A V", 1), None, "a space has no glyph");
    assert_eq!(spaced.pen_before("A V", 2), Some(spaced.glyphs[1].x), "the glyph after the space");
    let mixed = layout(&face, "אab", 16., f32::INFINITY, &mut scratch).unwrap();
    assert_eq!(mixed.pen_before("אab", 2), Some(mixed.glyphs[1].x));
}

#[test]
fn a_text_measured_again_at_its_own_width_keeps_its_line() {
    let face = font();
    let mut buffer = [0u8; 8192];
    let mut scratch = Scratch::new(&mut buffer);
    // The layout engine sizes a text to its width and measures it again at
    // that width. With padding around the text, the room comes back a
    // rounding step smaller than the text, and the last letter must not
    // move to a new line for that.
    let whole = layout(&face, "Open the box", 20.0, f32::INFINITY, &mut scratch).unwrap();
    let a_step_smaller = f32::from_bits(whole.width.to_bits() - 1);
    let again = layout(&face, "Open the box", 20.0, a_step_smaller, &mut scratch).unwrap();
    assert_eq!(again.lines, 1, "{}", again.width);
    // A line that is really too narrow still breaks, at its last space.
    let narrow = layout(&face, "Open the box", 20.0, whole.width - 2.0, &mut scratch).unwrap();
    assert_eq!(narrow.lines, 2);
}

#[test]
fn the_widest_word_is_named_and_a_word_breaks_only_when_longer_than_a_line() {
    let face = font();
    let mut buffer = [0u8; 8192];
    let mut scratch = Scratch::new(&mut buffer);
    let text = layout(&face, "aaa bbbbb", 20.0, f32::INFINITY, &mut scratch).unwrap();
    let word = layout(&face, "bbbbb", 20.0, f32::INFINITY, &mut scratch).unwrap();
    assert!((text.min_width - word.width).abs() < 0.001, "{}", text.min_width);
    // A word that fits in a line is kept whole, however little room is
    // left for it beside the word before: it moves to the next line.
    let moved = layout(&face, "aaa bbbbb", 20.0, text.min_width + 1.0, &mut scratch).unwrap();
    assert_eq!(moved.lines, 2);
    assert!((moved.width - text.min_width).abs() < 0.001, "{}", moved.width);
    // A word longer than a line is broken, and is the one run not kept.
    let broken = layout(&face, "aaaaaaaaaaaaaaaaaaaa", 20.0, 60.0, &mut scratch).unwrap();
    assert!(broken.lines > 1 && broken.min_width > 60.0, "{} {}", broken.lines, broken.min_width);
}
