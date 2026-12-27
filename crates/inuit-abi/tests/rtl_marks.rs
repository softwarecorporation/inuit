use inuit_core::{read_view_ir, scratch::Scratch};
use inuit_layout::layout;
use inuit_text::{Face, SingleFace, layout_styled};

#[test]
fn geist_double_t_keeps_the_host_line_break_and_field_stops() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"text","content":"The little fox ran over the hill near a lake",
        "style":{"fontSize":13.5,"lineHeight":17.25}},{"kind":"input","bind":"s"}]}"#;
    let data = br##"{"s":"little","inuit":{"fields":{"#1":{"caret":3,"anchor":2}}}}"##;
    let expected = host.frame(ir, data, 129.0625, 160., 1.).unwrap();
    let mut bytes = vec![0; 128 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(data), 1., scratch).unwrap();
    let actual = layout(&screen, 129.0625, 160., &mut SingleFace(&face), scratch).unwrap();
    assert_eq!(expected.layout.nodes[1].text.unwrap().lines, 2);
    assert_eq!(actual.nodes[1].rect, expected.layout.nodes[1].rect);
    let field = actual.nodes[2];
    assert_eq!(field.text.unwrap().glyphs.len(), 5);
    assert_eq!(field.cells().len(), 6);
    assert_eq!(field.caret.unwrap(), expected.layout.nodes[2].caret.unwrap());
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn mixed_inline_labels_keep_span_colours_in_both_directions() {
    let labels = ["AV אב", "אב AV", "A א B", "אבגד", "אב גד", "אבגד אבגד", "fi אב five", "א five", "אב five", "אב fly",
        "אב five  גד", "fi אב  five", "five", "Plain text", "AVA", "1234567", "Item-04", "1.2.3", "A, B, C",
        "אב 12", "12 אב", "אב12גד", "אב 12 34", "אב 12  34", " 12 אב ", "A 1 אב", "אב 1 A", "A אב 1", "אב A 1",
        "אב 1 five", "A אב 12 גד", "אב A 12 גד"];
    for spacing in [0, 2] {
        for clamp in [None, Some((30, 0)), Some((30, 1)), Some((18, 2)), Some((12, 1))] {
            check_inline_labels(&labels, 12, 14, spacing, clamp, None);
        }
    }
    check_inline_labels(&["Space 123 אבג English דהו 45", "אבג 123 Space דהו 45 English"], 15, 20, 0, Some((112, 0)), None);
    check_inline_labels(&["אב1A", "אבA", "א1fi"], 15, 20, 0, Some((112, 0)), None);
    check_inline_labels(&["אב1A2גד3B"], 15, 20, 0, Some((40, 0)), None);
    for clamp in [None, Some((60, 0)), Some((52, 1))] {
        check_inline_labels(&["אב $12.30", "אב -12 A", "A אב 20% B", "אב #42", "אב 12+3", "אב fi $2"], 12, 16, 0, clamp, None);
        check_inline_labels(&["אב ₪12.30", "A אב 12€ B", "אב £$2%", "אב 4−5", "אב fi ₪2"], 12, 16, 0, clamp, None);
    }
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn inline_tracking_follows_the_previous_cluster_across_focus_and_wraps() {
    check_inline_labels(&["אAi.", "א.i", "אA.,", "אA.ב"], 12, 16, 0, Some((20, 0)), Some((-4, -4)));
    for gap in [-4, -6] {
        check_inline_labels(&["1 iא", "א .i"], 12, 16, 0, Some((40, 0)), Some((gap, gap)));
    }
    check_inline_labels(&["e\u{301}abc", "A\u{301}B!"], 18, 22, 0, None, Some((3, -1)));
    for clamp in [None, Some((56, 1)), Some((36, 0))] {
        check_inline_labels(&["ABCD", "אבגד", "אב 12", "A B C", "1234", "fi five"], 18, 22, 0, clamp, Some((3, -1)));
    }
    for clamp in [None, Some((58, 1))] {
        check_inline_labels(&["Été café", "A\tBC D", "אב, 12.3"], 18, 22, 0, clamp, Some((3, -1)));
    }
    for gap in [0, -4, -6] {
        for clamp in [Some((10, 1)), Some((10, 2)), Some((64, 1))] {
            check_inline_labels(&["  ", " \t ", "\t\t"], 12, 16, 0, clamp, Some((gap, gap)));
        }
        check_inline_labels(&[" AאAאAאAא", "\tא1א1א1א1", " \tAאAאAאAא"], 12, 16, 0, Some((10, 1)), Some((gap, gap)));
        check_inline_labels(&["\tא1א1א1א1", " \tAאAאAאAא"], 12, 14, 0, Some((12, 1)), Some((gap, gap)));
        check_inline_labels(&[" \tא1א1א1א1", "  א1א1א1א1"], 12, 16, 0, Some((12, 2)), Some((gap, gap)));
        check_inline_labels(&["א.iWWWWWWWWA", "א.iWWWWWWWW\tA", "Aא.WWWWWWWWA", "Aא.WWWWWWWW\tA"],
            12, 16, 0, Some((16, 1)), Some((gap, gap)));
        for clamp in [Some((40, 0)), Some((16, 1)), Some((12, 2))] {
            check_inline_labels(&["א\t1", "אi\t1", "א.\tA", "Aא\tא", "1i\tא"], 12, 16, 0, clamp, Some((gap, gap)));
            check_inline_labels(&["אe\u{301}", "e\u{301}אב", "אA\u{301}ב", "c\u{327}אב", "אe\u{301}   "],
                12, 16, 0, clamp, Some((gap, gap)));
            check_inline_labels(&["אM\u{301}", "אx\u{301}fi", "x\u{301}\u{323}אב", "אe\u{301}\u{327}", "אx\u{301}\u{302}", "x\u{301}אבA"],
                12, 16, 0, clamp, Some((gap, gap)));
            check_inline_labels(&["אW\u{302}\u{301}W", "אX\u{301}", "X\u{323}\u{301}אב"], 12, 16, 0, clamp, Some((gap, gap)));
        }
    }
}

fn check_inline_labels(labels: &[&str], size: u8, height: u8, spacing: u8, clamp: Option<(u32, u32)>, gaps: Option<(i8, i8)>) {
    check_runs(labels, size, height, spacing, clamp, gaps, None);
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn guest_inline_sizes_share_the_host_baseline() {
    for sizes in [(18, 30), (30, 18), (12, 24), (36, 10), (10, 36)] {
        check_runs(&["AB", "A\tBC", "אבגד", "e\u{301}abc", "five"], 18, 22, 0, None, None, Some(sizes));
        check_runs(&["ABCD", "A B C", "אבגד", "ABCDEFGH", "A BC DEF", "אבגדהוזח"], 18, 22, 0, Some((48, 0)), None, Some(sizes));
        check_runs(&["ABCDEF"], 18, 22, 0, Some((48, 1)), None, Some(sizes));
    }
}

fn check_runs(labels: &[&str], size: u8, height: u8, spacing: u8, clamp: Option<(u32, u32)>, gaps: Option<(i8, i8)>, sizes: Option<(u8, u8)>) {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let font = std::fs::read(path).unwrap();
    check_font(font, labels, size, height, spacing, clamp, Runs { gaps, sizes, ..Runs::default() });
}

#[test]
fn control_bytes_do_not_draw_the_missing_glyph_between_links() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    check_font(font.to_vec(), &["A\u{1}B", "A\u{7f}B", "A\u{85}B", "A\tB", "A\u{378}B"],
        18, 22, 0, None, Runs::default());
    for spacing in [0, 2] {
        check_font(font.to_vec(), &["AVATAR\nXYZ", "AVATAR\u{1}XYZ"],
            18, 22, spacing, Some((40, 2)), Runs::default());
        for width in [18, 36, 50] {
            check_font(font.to_vec(), &["AB\r\nCD", "AB\nCD", "AV\nXYZ", "A\u{1}BCD", "AB\u{1}CD", "A\u{85}BCD", "AB\u{378}CD"],
                18, 22, spacing, Some((width, 1)), Runs::default());
        }
    }
}

#[test]
fn wrapped_pairs_fit_without_their_next_letter() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let mut bytes = vec![0; 64 * 1024];
    // The A fits alone. Neither AV nor A followed by the marker fits.
    for (text, width, lines, expected) in [("AVA", 14, 2, "A…"), ("AV", 24, 1, "…"), ("Toa", 22, 1, "…")] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"text","content":text,
            "style":{"width":width,"fontSize":18,"lineClamp":lines}}]}).to_string();
        let frame = host.frame(ir.as_bytes(), b"{}", 300., 100., 1.).unwrap();
        let guest = layout(&frame.screen, 300., 100., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap();
        for laid in [&frame.layout, &guest] {
            let label = laid.nodes[1].text.unwrap();
            assert!(label.glyphs.iter().map(|g| g.glyph).eq(expected.chars().map(|c| face.glyph(c))));
            let widest = expected.chars().map(|c| face.advance(face.glyph(c)) * 18.).fold(0., f32::max);
            assert_eq!(label.width, widest);
        }
    }
    // A word moved past a space or slash may still need a second break.
    for (text, width, lines) in [
        ("i WW", 32, 3), ("i/WW", 32, 3), ("i WW", 39, 2), ("i WWW", 50, 3), ("To/AVWW", 37, 4),
    ] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"text","content":text,
            "style":{"width":width,"fontSize":18}}]}).to_string();
        let frame = host.frame(ir.as_bytes(), b"{}", 300., 100., 1.).unwrap();
        let guest = layout(&frame.screen, 300., 100., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap();
        for laid in [&frame.layout, &guest] {
            let label = laid.nodes[1].text.unwrap();
            assert!(label.width <= width as f32 + 0.01, "{text} at {width}: {label:?}");
            assert_eq!(label.lines, lines);
            let widest = label.glyphs.iter().map(|g| g.x + face.advance(g.glyph) * 18.).fold(0., f32::max);
            assert!((label.width - widest).abs() < 0.001, "{text}: {} vs {widest}", label.width);
        }
    }
    for (tracking, split) in [(-1, 6), (2, 1)] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"text","style":{
            "width":40,"fontSize":18,"lineHeight":22,"letterSpacing":tracking,"lineClamp":2},"parts":[
            {"kind":"expr","value":"a","link":"one","onClick":"/one"},
            {"kind":"expr","value":"b","link":"two","onClick":"/two"}]}]}).to_string();
        let (a, b) = "AVATAR\nXYZ".split_at(split);
        let data = serde_json::json!({"a":a,"b":b}).to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 300., 100., 1.).unwrap();
        let guest = layout(&frame.screen, 300., 100., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap();
        for laid in [&frame.layout, &guest] {
            let label = laid.nodes[1].text.unwrap();
            assert!(label.width <= 40.01, "{tracking}: {label:?}");
            assert_eq!(label.lines, 2);
            assert_eq!(label.glyphs.last().unwrap().glyph, face.glyph('…'));
        }
    }
}

#[test]
fn kerning_across_attached_marks_stays_in_the_base_span() {
    let geist = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    let instrument = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let labels = ["Ax\u{301}B", "x\u{301}\u{302}B!", "אx\u{301}B", "x\u{301}Bא"];
    for (font, widths) in [(geist.as_slice(), None), (instrument.as_slice(), Some((75, 100)))] {
        let runs = Runs { weights: Some((700, 400)), widths, ..Runs::default() };
        check_font(font.to_vec(), &labels, 24, 32, 0, None, runs);
    }
    // The next letter no longer kerns with the base after wrapping or clamping.
    for width in [42, 43] {
        check_font(geist.to_vec(), &["Ax\u{301}BBBB"], 24, 32, 0, Some((width, 1)), Runs::default());
    }
    check_font(geist.to_vec(), &["Ax\u{301}B"], 12, 16, 0, Some((22, 1)), Runs::default());
    check_font(instrument.to_vec(), &["אx\u{301}V"], 12, 16, 0, Some((13, 0)), Runs::default());
}

// Replace only Geist's GSUB in memory. The Latin script splits one accent
// into the requested glyphs and joins ff into one wider glyph.
fn split_accent_font(accent: char, base: char, mark: char) -> Vec<u8> {
    let mut font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec();
    let face = Face::new(&font, 0, 400).unwrap();
    let words: &[u16] = &[
        1, 0, 10, 32, 58, // header: scripts, features, lookups
        1, 0x6c61, 0x746e, 8, 4, 0, 0, 0xffff, 2, 0, 1, // latn
        2, 0x6363, 0x6d70, 14, 0x6c69, 0x6761, 20, 0, 1, 0, 0, 1, 1, // ccmp, liga
        2, 6, 34,
        2, 0, 1, 8, 1, 14, 1, 8, 2, face.glyph(base), face.glyph(mark), 1, 1, face.glyph(accent),
        4, 0, 1, 8, 1, 18, 1, 8, 1, 4, face.glyph('W'), 2, face.glyph('f'), 1, 1, face.glyph('f'),
    ];
    let record = font[12..].chunks_exact(16).find(|r| &r[..4] == b"GSUB").unwrap();
    let at = u32::from_be_bytes(record[8..12].try_into().unwrap()) as usize;
    assert!(words.len() * 2 <= u32::from_be_bytes(record[12..16].try_into().unwrap()) as usize);
    for (word, slot) in words.iter().zip(font[at..].chunks_exact_mut(2)) { slot.copy_from_slice(&word.to_be_bytes()); }
    font
}

#[test]
fn terminal_overlines_use_the_base_class_and_keep_the_default_width() {
    let original = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(original, 0, 400).unwrap();
    let mark = face.glyph('\u{301}');
    let narrow = face.glyph('\u{300}');
    let offset = |tag| {
        let r = original[12..].chunks_exact(16).find(|r| &r[..4] == tag).unwrap();
        u32::from_be_bytes(r[8..12].try_into().unwrap()) as usize
    };
    let mut font = original.to_vec();
    // Give U+0305 a zero-width glyph. Latin locl substitutes another one
    // after q only. An anchor or a spacing replacement needs different replay.
    let cmap = [0, 1, 3, 1, 0, 12, 6, 1560, 0, 0, 774];
    let ids = (0..=0x304).map(|c| face.glyph(char::from_u32(c).unwrap()));
    for (word, slot) in cmap.into_iter().chain(ids).chain([mark]).zip(font[offset(b"cmap")..].chunks_exact_mut(2)) {
        slot.copy_from_slice(&word.to_be_bytes());
    }
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"fontSize":16,"letterSpacing":-4}}]}"#;
    for (target, anchored, supported) in [(narrow, true, false), (face.glyph('A'), false, false), (narrow, false, true)] {
        let words = [
            1, 0, 10, 30, 44, 1, 0x6c61, 0x746e, 8, 4, 0, 0, 0xffff, 1, 0,
            1, 0x6c6f, 0x636c, 8, 0, 1, 0, 2, 6, 78,
            6, 0, 1, 8, 2, 16, 22, 30, 38, 2, 0, 46, // chained classes
            1, 1, mark, 1, face.glyph('q'), 1, 1, 1, mark, 1, 1, 1, mark, 1, 0,
            1, 4, 1, 1, 1, 0, 1, 0, 1, // one preceding class, one lookup
            1, 0, 1, 8, 2, 8, 1, target, 1, 1, mark,
        ];
        for (word, slot) in words.into_iter().zip(font[offset(b"GSUB")..].chunks_exact_mut(2)) {
            slot.copy_from_slice(&word.to_be_bytes());
        }
        if !anchored {
            let gpos = offset(b"GPOS");
            let at = original[gpos..].windows(4).position(|w| w == b"mark").unwrap();
            font[gpos + at + 3] = b'j';
        }
        let reader = Face::new(&font, 0, 400).unwrap();
        for (text, id) in [("אa\u{200b}\u{200d}q\u{305}", narrow), ("אa\u{200b}b\u{305}", mark)] {
            if !supported && id == mark { continue; }
            let data = serde_json::json!({"s":text}).to_string();
            let mut bytes = vec![0; 64 * 1024];
            let mem = &mut Scratch::new(&mut bytes);
            let screen = read_view_ir(ir, Some(data.as_bytes()), 1., mem).unwrap();
            let field = layout(&screen, 256., 40., &mut SingleFace(&reader), mem).unwrap().nodes[1];
            assert_eq!(!field.cells().is_empty(), supported, "{text} {target} {anchored}");
            if supported {
                let runs = inuit_text::shape(&reader, &[], text, 16.);
                assert_eq!(runs.glyphs.last().unwrap().id, id);
                let ink = field.text.unwrap().glyphs;
                assert_eq!(ink[2].glyph, id);
                assert_eq!(ink[2].x, ink[1].x + reader.advance(ink[1].glyph) * 16.);
            }
        }
    }
}

#[test]
fn a_dot_below_an_unanchored_ligature_uses_the_advanced_pen() {
    let original = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(original, 0, 400).unwrap();
    let (f, j) = (face.glyph('f'), face.glyph('j'));
    let record = original[12..].chunks_exact(16).find(|r| &r[..4] == b"GSUB").unwrap();
    let at = u32::from_be_bytes(record[8..12].try_into().unwrap()) as usize;
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"fontSize":11,"letterSpacing":-4}}]}"#;
    // Model FreeSerif's ffj before fj. A has a dot anchor; the operators do not.
    for (triple, rules, supported) in [(face.glyph('='), 2, true), (face.glyph('A'), 2, false), (face.glyph('='), 1, false)] {
        let words = [
            1, 0, 10, 30, 44, 1, 0x6c61, 0x746e, 8, 4, 0, 0, 0xffff, 1, 0,
            1, 0x6c69, 0x6761, 8, 0, 1, 0, 1, 4,
            4, 0, 1, 8, 1, 28, 1, 8, rules, 6, 14, triple, 3, f, j, face.glyph('+'), 2, j, 1, 1, f,
        ];
        let mut font = original.to_vec();
        for (word, slot) in words.into_iter().zip(font[at..].chunks_exact_mut(2)) { slot.copy_from_slice(&word.to_be_bytes()); }
        let reader = Face::new(&font, 0, 400).unwrap();
        for prefix in ["אf", "אff", "אf\u{200d}f"] {
            if rules == 1 && prefix == "אf" { continue; }
            let text = format!("{prefix}\u{2060}\u{200e}j\u{323}");
            let runs = inuit_text::shape(&reader, &[], &text, 11.);
            if rules == 1 { assert!(runs.glyphs.iter().any(|g| g.id == triple)); }
            let data = serde_json::json!({"s":text}).to_string();
            let mut bytes = vec![0; 64 * 1024];
            let mem = &mut Scratch::new(&mut bytes);
            let screen = read_view_ir(ir, Some(data.as_bytes()), 1., mem).unwrap();
            let field = layout(&screen, 256., 40., &mut SingleFace(&reader), mem).unwrap().nodes[1];
            assert_eq!(field.cells().iter().any(|cell| cell.level != 0), supported, "{text}");
            if !supported { continue; }
            let ink = field.text.unwrap().glyphs;
            assert_eq!(ink[0].glyph, if prefix == "אf" { face.glyph('+') } else { triple });
            assert_eq!(ink[1].glyph, face.glyph('\u{323}'));
            assert_eq!(ink[1].x, ink[0].x + reader.advance(ink[0].glyph) * 11.);
            assert_eq!(ink[1].baseline, ink[0].baseline);
            let stops = inuit_text::shaping::stops_spaced(&text, &runs, -4.);
            assert_eq!(field.cells().len() + 1, stops.len());
            for stop in stops {
                assert_eq!(inuit_layout::field_position(&text, field.cells(), 40., stop.byte).0, stop.x);
            }
        }
    }
}

#[test]
fn a_reexpanded_accent_after_two_controls_keeps_one_field_stop() {
    let font = split_accent_font('é', 'e', '\u{301}');
    let mut spacing = font.clone();
    let acute = Face::new(&font, 0, 400).unwrap().glyph('\u{301}');
    let metrics = spacing[12..].chunks_exact(16).find(|r| &r[..4] == b"hmtx").unwrap();
    let at = u32::from_be_bytes(metrics[8..12].try_into().unwrap()) as usize + usize::from(acute) * 4;
    spacing[at..at + 2].copy_from_slice(&500u16.to_be_bytes());
    assert!(Face::new(&spacing, 0, 400).unwrap().advance(acute) > 0.);
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"fontSize":11,"letterSpacing":-4}}]}"#;
    let rejected = [spacing, split_accent_font('é', 'x', '\u{301}'), split_accent_font('é', 'e', '\u{300}')];
    for text in ["א\u{200b}\u{200d}e\u{301}", "א\u{200b}\u{200d}é"] {
        let data = serde_json::json!({"s":text}).to_string();
        let mut bytes = vec![0; 64 * 1024];
        let mem = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir, Some(data.as_bytes()), 1., mem).unwrap();
        for other in &rejected {
            let face = Face::new(other, 0, 400).unwrap();
            let field = layout(&screen, 256., 40., &mut SingleFace(&face), mem).unwrap().nodes[1];
            assert!(field.cells().is_empty());
        }
        let face = Face::new(&font, 0, 400).unwrap();
        let field = layout(&screen, 256., 40., &mut SingleFace(&face), mem).unwrap().nodes[1];
        let runs = inuit_text::shape(&face, &[], text, 11.);
        let stops = inuit_text::shaping::stops_spaced(text, &runs, -4.);
        assert_eq!(field.cells().len() + 1, stops.len());
        for stop in stops {
            assert_eq!(inuit_layout::field_position(text, field.cells(), 40., stop.byte).0, stop.x);
        }
    }
}

#[test]
fn terminal_expansions_require_a_final_latin_letter_and_an_exact_split() {
    let font = split_accent_font('Ā', 'A', '\u{304}');
    let face = Face::new(&font, 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"fontSize":11,"letterSpacing":-4}}]}"#;
    for (suffix, supported) in [("Ā", true), ("Āx", false), ("Ā\u{301}", false), ("α", false), ("é", false)] {
        let data = serde_json::json!({"s":format!("אa\u{200b}\u{200d}{suffix}")}).to_string();
        let mut bytes = vec![0; 64 * 1024];
        let mem = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir, Some(data.as_bytes()), 1., mem).unwrap();
        let field = layout(&screen, 256., 40., &mut SingleFace(&face), mem).unwrap().nodes[1];
        assert_eq!(!field.cells().is_empty(), supported, "{suffix}");
    }
}

#[test]
fn intact_variable_letters_after_two_controls_keep_their_visual_stops() {
    for font in [include_bytes!("../../../examples/fonts/Geist[wght].ttf").as_slice(),
        include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf").as_slice()] {
        let face = Face::new(font, 0, 400).unwrap();
        for (weight, width) in [(400, 100), (600, 83)] {
            let ir = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"s",
                "style":{"fontSize":11,"letterSpacing":-4,"fontWeight":weight,"fontWidth":width}}]}).to_string();
            for text in ["אa\u{200b}\u{200d}é", "אa\u{feff}\u{200b}Ů", "א\u{2060}\u{200e}é"] {
                let data = serde_json::json!({"s":text}).to_string();
                let mut bytes = vec![0; 64 * 1024];
                let mem = &mut Scratch::new(&mut bytes);
                let screen = read_view_ir(ir.as_bytes(), Some(data.as_bytes()), 1., mem).unwrap();
                let field = layout(&screen, 256., 40., &mut SingleFace(&face), mem).unwrap().nodes[1];
                let styled = Face::with_axes(font, 0, weight, screen.nodes[1].style.axes).unwrap();
                let runs = inuit_text::shape(&styled, &[], text, 11.);
                let stops = inuit_text::shaping::stops_spaced(text, &runs, -4.);
                assert_eq!(field.cells().len() + 1, stops.len(), "{text:?}");
                for stop in stops {
                    assert_eq!(inuit_layout::field_position(text, field.cells(), 40., stop.byte).0, stop.x);
                }
            }
        }
    }
}

#[test]
fn latin_composition_follows_the_fonts_final_substitution() {
    use inuit_text::TextMeasurer;
    let font = split_accent_font('é', 'e', '\u{301}');
    let face = Face::new(&font, 0, 400).unwrap();
    let mut bytes = [0; 4096];
    let laid = SingleFace(&face).measure("e\u{301}i\u{301}", 16., 400, inuit_core::tree::Family::Sans, 96.,
        &mut Scratch::new(&mut bytes)).unwrap();
    let [base, mark, joined] = laid.glyphs else { panic!("{:?}", laid.glyphs) };
    assert_eq!([base.glyph, mark.glyph, joined.glyph], [face.glyph('e'), face.glyph('\u{301}'), face.glyph('í')]);
    // One extra accent and one fewer letter leave the glyph count unchanged.
    check_font(font.clone(), &["éfi", "fié", "éff", "ffé", "éffi", "ffiéé"], 16, 22, 0, None,
        Runs { colours_only: true, ..Runs::default() });
    check_font(font, &["e\u{301}B", "אA\u{301}V", "i\u{301}B", "éB", "אÁV", "íB", "éé"], 16, 22, 0, Some((96, 0)), Runs::default());
}

#[test]
fn contextual_dotless_j_keeps_the_accent_in_its_span() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    check_font(font.to_vec(), &["j\u{302}B", "אj\u{302}B", "jB"], 16, 22, 0, Some((96, 0)), Runs::default());
}

#[test]
fn accents_without_a_positioning_header_stack_on_the_base() {
    let mut font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec();
    let count = u16::from_be_bytes([font[4], font[5]]);
    let record = font[12..].chunks_exact(16).take(usize::from(count)).position(|r| &r[..4] == b"GPOS").unwrap();
    let length = 12 + record * 16 + 12;
    // A readable header with missing lookups must not enable fallback placement.
    for bytes in [10u32, 8, 0] {
        font[length..length + 4].copy_from_slice(&bytes.to_be_bytes());
        check_font(font.clone(), &["x\u{301}B", "אx\u{301}\u{302}B", "q\u{323}B"], 16, 22, 0, Some((96, 0)), Runs::default());
    }
}

#[test]
fn missing_dot_below_moves_and_wraps_with_the_linked_base() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    assert_eq!(Face::new(font, 0, 400).unwrap().glyph('\u{323}'), 0);
    for clamp in [None, Some((13, 0)), Some((22, 1)), Some((15, 2))] {
        let runs = Runs { weights: Some((700, 400)), widths: Some((75, 100)), ..Runs::default() };
        check_font(font.to_vec(), &["אq\u{323}B", "אX\u{323}\u{301}B", "X\u{301}\u{323}Bא"], 12, 16, 0, clamp, runs);
    }
}

#[test]
fn linked_numbers_inherit_script_inside_their_span() {
    let geist = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    // In A|12ב, Hebrew disables Latin GPOS. In A12|ב, the same digits
    // follow Latin, and the pair must retain its adjustment.
    check_edges(geist, &[("אA12בB", 64, 0, 0, [3, 5]), ("אA12בB", 15, 2, -2, [2, 3])]);
    check_edges(geist, &[("אffi12בB", 9, 0, -6, [4, 5])]);
    // At 11 the joined tt precedes the digits on the same line. At 16
    // the next line starts with 12 and ends with the Hebrew letter.
    check_edges(geist, &[("אtt12בB", 11, 0, -6, [3, 4]), ("אtt12בB", 16, 0, -2, [2, 8])]);
    for (width, gap) in [(11, -6), (16, -2), (20, 0)] {
        check_font(geist.to_vec(), &["אtt12בB"], 12, 16, 0, Some((width, 0)), Runs {
            gaps: Some((gap, gap)), ..Runs::default()
        });
    }
    check_font(geist.to_vec(), &["אA12בB", "A12ב", "א12A"], 12, 16, 0, Some((64, 0)), Runs::default());
    let instrument = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    check_font(instrument.to_vec(), &["אA1,2בB", "אtt12בB"], 12, 16, 0, Some((15, 2)), Runs {
        gaps: Some((-2, -2)), widths: Some((75, 100)), weights: Some((700, 400)), ..Runs::default()
    });
}

#[test]
fn focused_link_spans_a_retreating_number_in_visual_order() {
    let instrument = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    check_font(instrument.to_vec(), &["אA12בB"], 12, 16, 0, Some((64, 0)), Runs {
        gaps: Some((-6, -6)), widths: Some((75, 100)), weights: Some((700, 400)), ..Runs::default()
    });
}

#[test]
fn mixed_links_share_the_exact_visual_edge() {
    let instrument = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let geist = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    check_edges(instrument, &[
        ("אq\u{323}B", 32, 1, 0, [3, 5]), ("אx\u{350}B", 32, 1, 0, [3, 5]), ("אq\u{323} B", 13, 0, -6, [3, 5]),
        ("אxB", 15, 2, 0, [2, 3]), ("אxB", 13, 0, -6, [2, 3]), ("אxB", 32, 1, -2, [2, 3]),
    ]);
    check_edges(geist, &[("q\u{323}אב", 64, 0, -6, [3, 5]), ("אxB", 13, 0, -2, [2, 3])]);
    check_font(instrument.to_vec(), &["א x\u{301}B"], 12, 16, 0, None, Runs::default());
}

fn check_edges(font: &[u8], cases: &[(&str, u32, u32, i8, [usize; 2])]) {
    let face = Face::new(font, 0, 400).unwrap();
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let mut bytes = vec![0; 64 * 1024];
    for &(text, width, clamp, gap, splits) in cases {
        for split in splits {
            let (a, b) = text.split_at(split);
            let ir = serde_json::json!({"version":7,"root":[{"kind":"text","style":{
                "width":width,"lineClamp":clamp,"fontSize":12,"lineHeight":16,"letterSpacing":gap},"parts":[
                {"kind":"literal","value":a,"link":"one","onClick":"/one"},
                {"kind":"literal","value":b,"link":"two","onClick":"/two"}]}]}).to_string();
            let frame = host.frame(ir.as_bytes(), b"{}", 96., 192., 1.).unwrap();
            let guest = layout(&frame.screen, 96., 192., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap();
            let label = frame.layout.nodes[1];
            for cell in label.cells() {
                for edge in [label.text_origin.0 + cell.left, label.text_origin.0 + cell.right] {
                    for x in [edge.next_down(), edge, edge.next_up()] {
                        let hit = |laid| inuit_scene::link_at(&frame.screen, laid, 1, x, cell.top + 8.).map(|l| l.key);
                        assert_eq!(hit(&guest), hit(&frame.layout), "{a}|{b} at {x}");
                    }
                }
            }
        }
    }
}

#[test]
fn terminal_marks_keep_raster_columns_and_cluster_stops() {
    let instrument = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf").as_slice();
    let geist = include_bytes!("../../../examples/fonts/Geist[wght].ttf").as_slice();
    let regular = include_bytes!("../../../examples/fonts/Geist-Regular.ttf").as_slice();
    let split = split_accent_font('Ả', 'A', '\u{309}');
    // The mark in K-grave and the base in z-hook sit just below a half pixel.
    for (font, text, weight, gap) in [(instrument, "אa\u{200f}\u{200c}K\u{300}", 600, -1),
        (instrument, "אt\u{200b}\u{200d}z\u{309}", 400, -4), (instrument, "אt\u{2060}\u{200e}z\u{309}", 400, 2),
        // Instrument lacks Ẽ and ǵ. Geist has ỷ even though plain shaping leaves it split.
        (instrument, "אa\u{200b}\u{200d}E\u{303}", 600, 2), (instrument, "אf\u{2060}\u{200e}g\u{301}", 600, 2),
        (instrument, "אa\u{200b}\u{200d}q\u{5b0}", 600, -4), (geist, "אf\u{2060}\u{200e}a\u{5b8}", 600, 2),
        (instrument, "אa\u{200d}q\u{305}", 600, 2), (geist, "אa\u{200b}\u{200d}q\u{33f}", 600, -4),
        // Instrument joins ffi. Geist prefers ff, leaving i with the missing mark.
        (instrument, "אff\u{200d}\u{200b}i\u{305}", 600, -8), (geist, "אff\u{200d}\u{200b}i\u{305}", 600, 2),
        (regular, "אff\u{2060}\u{200e}i\u{305}", 400, -4), (regular, "אfff\u{2060}\u{200e}i\u{305}", 400, -4),
        (geist, "אa\u{200b}\u{200d}y\u{309}", 600, 2),
        (geist, "אf\u{2060}\u{200e}i\u{301}", 600, 2), (instrument, "אf\u{2060}\u{200e}l\u{30c}", 600, -4),
        (geist, "אff\u{2060}\u{200e}i\u{301}", 600, -8), (instrument, "אffi\u{2060}\u{200e}l\u{30c}", 600, 2),
        // The static face maps ỷ, lacks ǵ, and does not join f with í.
        (regular, "אa\u{200b}\u{200d}y\u{309}", 400, 2), (regular, "אa\u{200b}\u{200d}g\u{301}", 400, 2),
        (regular, "אf\u{2060}\u{200e}i\u{301}", 400, 2), (split.as_slice(), "אa\u{200b}\u{200d}A\u{309}", 400, 2)] {
        let face = Face::new(font, 0, 400).unwrap();
        let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let ir = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"s","style":{
            "width":128,"height":24,"fontWeight":weight,"fontWidth":83,"fontSize":11,"letterSpacing":gap,"lineHeight":12}}]}).to_string();
        let data = serde_json::json!({"s":text}).to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 128., 32., 1.).unwrap();
        let mut bytes = vec![0; 64 * 1024];
        let guest = layout(&frame.screen, 128., 32., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).unwrap().nodes[1];
        let expected = frame.layout.nodes[1];
        assert_eq!(guest.text_origin, expected.text_origin);
        let ink = |g: &inuit_text::Placed| (g.glyph, g.x, g.baseline);
        assert_eq!(guest.text.unwrap().glyphs.iter().map(ink).collect::<Vec<_>>(), expected.text.unwrap().glyphs.iter()
            .filter(|g| g.glyph != face.glyph(' ')).map(ink).collect::<Vec<_>>(), "{text:?}");
        let styled = Face::with_axes(font, 0, weight, frame.screen.nodes[1].style.axes).unwrap();
        let runs = inuit_text::shape(&styled, &[], text, 11.);
        for stop in inuit_text::shaping::stops_spaced(text, &runs, gap as f32) {
            assert_eq!(inuit_layout::field_position(text, guest.cells(), 12., stop.byte).0, stop.x);
        }
    }
}

#[test]
fn marked_field_midpoint_breaks_ties_by_source_byte() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = Face::new(font, 0, 400).unwrap();
    let text = "אx\u{301}Bג";
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"fontSize":20,"letterSpacing":-4}}]}"#;
    let values = serde_json::json!({"s":text}).to_string();
    let mut bytes = vec![0; 64 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(values.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let stops = inuit_text::shaping::stops_spaced(text, &inuit_text::shape(&face, &[], text, 20.), -4.);
    for stop in stops {
        assert_eq!(inuit_layout::field_position(text, field.cells(), 40., stop.byte).0, stop.x);
    }
    assert_eq!(inuit_layout::field_hit(text, field.cells(), 40., 6., 0.), 6);
}

#[test]
fn focused_accents_keep_variable_advances_across_spaces() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let runs = Runs { weights: Some((700, 400)), widths: Some((75, 100)), ..Runs::default() };
    check_font(font.to_vec(), &["q\u{301}q\u{302} B", "x\u{301} A", "A e\u{301}B", "e\u{328}\u{301} A",
        "x\u{301}\u{302} B", "x\u{301}\u{323} B", "x\u{323}\u{301} B"], 24, 32, 0, None, runs);
}

#[test]
fn focused_links_keep_variable_advances_across_controls() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let runs = Runs { weights: Some((700, 400)), widths: Some((75, 100)), ..Runs::default() };
    check_font(font.to_vec(), &["A\u{200f}ve", "A\nB BC"], 24, 32, 0, Some((132, 0)), runs);
}

#[derive(Default, Debug)]
struct Runs {
    colours_only: bool,
    gaps: Option<(i8, i8)>,
    sizes: Option<(u8, u8)>,
    weights: Option<(u16, u16)>,
    widths: Option<(u8, u8)>,
}

#[test]
fn guest_inline_weights_follow_the_host_across_focus_and_wraps() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    for weights in [(400, 700), (700, 400), (700, 700), (500, 550)] {
        for clamp in [None, Some((54, 0)), Some((54, 1))] {
            check_font(font.to_vec(), &["AB", "ABCDE", "A B C", "five"], 24, 32, 0, clamp, Runs { weights: Some(weights), ..Runs::default() });
        }
    }
}

#[test]
fn guest_inline_widths_follow_the_host_across_focus_and_wraps() {
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    for (widths, weights) in [((75, 100), None), ((100, 75), Some((400, 700))), ((85, 90), Some((700, 400)))] {
        for clamp in [None, Some((54, 0)), Some((54, 1))] {
            check_font(font.to_vec(), &["AB", "ABCDE", "A B C", "five"], 24, 32, 0, clamp, Runs { weights, widths: Some(widths), ..Runs::default() });
        }
    }
}

fn check_font(font: Vec<u8>, labels: &[&str], size: u8, height: u8, spacing: u8, clamp: Option<(u32, u32)>, runs: Runs) {
    let Runs { gaps, sizes, weights, widths, colours_only } = runs;
    use inuit_abi::{OK, RenderCache, RenderReport, RenderRequest, inuit_render, inuit_render_cached};
    let mut host = inuit::Host::new(font.clone(), 0).unwrap();
    let mut style = serde_json::json!({"id":"route","fontSize":size,"letterSpacing":spacing});
    if let Some((width, lines)) = clamp {
        style["width"] = width.into();
        style["lineHeight"] = height.into();
        if lines > 0 { style["lineClamp"] = lines.into(); }
    }
    let mut ir = serde_json::json!({"version":7,"root":[{"kind":"text","style":style,"parts":[
        {"kind":"expr","value":"a"},
        {"kind":"expr","value":"b","style":{"foregroundColor":"#ff0000"}}]}]});
    if !colours_only {
        for (i, key) in ["one", "two"].into_iter().enumerate() {
            ir["root"][0]["parts"][i]["link"] = key.into();
            ir["root"][0]["parts"][i]["onClick"] = format!("/{key}").into();
        }
    }
    if let Some((a, b)) = gaps {
        let parts = &mut ir["root"][0]["parts"];
        parts[0]["style"]["letterSpacing"] = a.into();
        parts[1]["style"]["letterSpacing"] = b.into();
    }
    if let Some((a, b)) = sizes {
        let parts = &mut ir["root"][0]["parts"];
        parts[0]["style"]["fontSize"] = a.into();
        parts[1]["style"]["fontSize"] = b.into();
    }
    if let Some((a, b)) = weights {
        let parts = &mut ir["root"][0]["parts"];
        parts[0]["style"]["fontWeight"] = a.into();
        parts[1]["style"]["fontWeight"] = b.into();
    }
    if let Some((a, b)) = widths {
        let parts = &mut ir["root"][0]["parts"];
        parts[0]["style"]["fontWidth"] = a.into();
        parts[1]["style"]["fontWidth"] = b.into();
    }
    let ir = ir.to_string();
    let ir = ir.as_bytes();
    let mut scratch = vec![0; 1 << 20];
    let mut bytes = vec![0; font.len() + 256 * 1024];
    let mut cache = RenderCache { data: bytes.as_mut_ptr(), len: bytes.len() as u32, ..Default::default() };
    let mut retained = vec![0; 300 * 100 * 4];
    let mut direct = vec![0; retained.len()];
    let marker = if clamp == Some((12, 1)) {
        // DejaVu's ellipsis is exactly one em. No hidden link may colour
        // or underline it, including when that link has focus.
        let label = r#"{"version":7,"root":[{"kind":"text","content":"…","style":{"fontSize":12,"lineHeight":14}}]}"#;
        Some(inuit::software(&host.frame(label.as_bytes(), b"{}", 300., 100., 1.).unwrap()))
    } else { None };
    let focus: &[&str] = if colours_only { &["", ""] } else { &["", "one", "two", "", ""] };
    for text in labels {
        for (at, step) in text.char_indices().skip(1).flat_map(|(at, _)| (0..focus.len()).map(move |step| (at, step))) {
            let key = focus[step];
            let (a, b) = text.split_at(at);
            let mut data = serde_json::json!({"a":a,"b":b});
            if !key.is_empty() { data["inuit"] = serde_json::json!({"focus":{(format!("screen/route/{key}")): {}}}); }
            let data = data.to_string();
            let frame = host.frame(ir, data.as_bytes(), 300., 100., 1.).unwrap();
            assert_eq!(frame.screen.nodes[1].inline.iter().any(|s| s.focused), !key.is_empty());
            if (gaps.is_some() || sizes.is_some() || weights.is_some() || widths.is_some()) && step == 0 {
                let face = Face::new(&font, 0, 400).unwrap();
                let guest = layout(&frame.screen, 300., 100., &mut SingleFace(&face), &mut Scratch::new(&mut scratch)).unwrap();
                let actual = guest.nodes[1].text.unwrap();
                let wanted = frame.layout.nodes[1].text.unwrap();
                assert!((actual.width - wanted.width).abs() < 0.001 && (actual.height - wanted.height).abs() < 0.001
                    && actual.lines == wanted.lines, "{data} {clamp:?} {runs:?}: {actual:?} vs {wanted:?}");
            }
            let expected = inuit::software(&frame);
            if let Some(marker) = &marker { assert!(&expected == marker, "marker only: {data}"); }
            let mut req = RenderRequest {
                view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
                context: data.as_ptr(), context_len: data.len() as u32,
                font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
                width: 300., height: 100., scale: 1., pixels: direct.as_mut_ptr(), stride: 1200,
                scratch: scratch.as_mut_ptr(), scratch_len: scratch.len() as u32,
            };
            let mut report = RenderReport::default();
            // SAFETY: buffers are disjoint; only the retained pixels and cache survive edits.
            assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
            assert!(direct == expected, "fresh clamp={clamp:?} spacing={spacing} gaps={gaps:?} {data}");
            scratch.fill(0xa5);
            req.pixels = retained.as_mut_ptr();
            assert_eq!(unsafe { inuit_render_cached(&req, &mut report, &mut cache) }, OK);
            assert!(retained == expected, "cached clamp={clamp:?} spacing={spacing} gaps={gaps:?} {data}");
            if step != 0 { assert_eq!(cache.measured, 0, "focus or replay: {data}"); }
        }
    }
}

#[test]
#[ignore = "requires DejaVu Sans Mono (INUIT_MONO_FONT)"]
fn monospaced_marks_do_not_advance_links_or_field_stops() {
    let path = std::env::var_os("INUIT_MONO_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSansMono.ttf".into());
    let font = std::fs::read(path).unwrap();
    let face = Face::new(&font, 0, 400).unwrap();
    assert!(face.advance(face.glyph('\u{301}')) > 0.);
    let text = "x\u{301}fi";
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","style":{"fontSize":20}}]}"#;
    let values = serde_json::json!({"s":text}).to_string();
    let mut bytes = vec![0; 64 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(values.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let host = layout_styled(&face, &[], text, &screen.nodes[1].style, 256., scratch).unwrap();
    assert_eq!(field.text.unwrap().glyphs, host.glyphs);
    for c in host.cells {
        assert_eq!(inuit_layout::field_hit(text, field.cells(), 40., c.left, 0.), c.start);
    }
    check_font(font, &["אX\u{301}B", "x\u{301}\u{302}B", "אq\u{323}"], 16, 22, 0, Some((32, 1)),
        Runs { gaps: Some((-4, -4)), ..Runs::default() });
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn plain_accents_follow_their_base_even_after_a_repeated_pair() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let data = std::fs::read(path).unwrap();
    let face = Face::new(&data, 0, 400).unwrap();
    let text = "X\u{301}X\u{301}x\u{301}x\u{301}X\u{323}\u{301}";
    let ir = serde_json::json!({"version":7,"root":[{"kind":"text","content":text}]}).to_string();
    let mut bytes = vec![0; 64 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir.as_bytes(), None, 1., scratch).unwrap();
    let guest = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    let host = layout_styled(&face, &[], text, &screen.nodes[1].style, 256., scratch).unwrap();
    assert_eq!(guest.text.unwrap().glyphs, host.glyphs);
}

#[test]
#[ignore = "requires DejaVu Sans with Hebrew positioning tables"]
fn hebrew_marks_follow_host_ink() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let data = std::fs::read(path).expect("read DejaVu Sans");
    let face = Face::new(&data, 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s",
        "style":{"width":256,"height":40,"padding":0,"fontSize":20,"letterSpacing":1.5}}]}"#;
    for text in [
        "אַב", "בּ", "א\u{301}", "12שָׁב  ",
        "בַּג", "בַּג", // Two anchors on the letter, in either input order.
        "שָׁ", "שָׁ", "שָּׁ", // The shin dot is itself a GDEF base.
        "ב\u{301}ַ", "ב\u{5b7}\u{5b0}\u{5bd}",
    ] {
        let mut bytes = vec![0; 64 * 1024];
        let scratch = &mut Scratch::new(&mut bytes);
        let values = format!(r#"{{"s":"{text}"}}"#);
        let screen = read_view_ir(ir, Some(values.as_bytes()), 1., scratch).unwrap();
        let field = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        let host = layout_styled(&face, &[], text, &screen.nodes[1].style, f32::INFINITY, scratch).unwrap();
        let plain = field.text.unwrap();
        assert!((plain.width - host.width).abs() < 0.001, "{text}");
        assert_eq!(plain.glyphs.len(), host.glyphs.len());
        for (actual, expected) in plain.glyphs.iter().zip(host.glyphs) {
            assert!((actual.x - expected.x).abs() < 0.001, "{text}: {actual:?} vs {expected:?}");
            assert_eq!((actual.glyph, actual.baseline), (expected.glyph, expected.baseline), "{text}");
        }
    }

    // Mixed-script fields still draw the source run, including the plain pen offset.
    let mut bytes = vec![0; 64 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(r#"{"s":"בּa"}"#.as_bytes()), 1., scratch).unwrap();
    let field = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    assert!(field.cells().is_empty());
    let [bet, dot, latin] = field.text.unwrap().glyphs else { panic!("expected three glyphs") };
    assert_eq!((bet.glyph, dot.glyph, latin.glyph), (face.glyph('ב'), face.glyph('\u{5bc}'), face.glyph('a')));
    assert_eq!(dot.x, face.advance(bet.glyph) * 20.);

    // A label can give each mark its own colour, so it still needs source order.
    let label = r#"{"version":7,"root":[{"kind":"text","content":"שָׁ"}]}"#;
    let screen = read_view_ir(label.as_bytes(), None, 1., scratch).unwrap();
    let label = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    assert!(label.text.unwrap().glyphs.iter().map(|g| g.glyph).eq("שָׁ".chars().map(|c| face.glyph(c))));
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn hebrew_joiners_keep_the_line_feed_at_the_visual_start() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let font = std::fs::read(path).expect("read the Hebrew test font");
    let face = Face::new(&font, 0, 400).expect("open the Hebrew test face");
    for (text, width, top, cluster) in [
        ("א\u{200d}\n", 100, 0., 0..5), ("אב\u{200d}\na", 100, 0., 2..7),
        ("\tא\u{200d}\u{200d}\n\na", 100, 0., 1..9), ("\tא\u{200d}\u{200d}\n", 12, 16., 1..9),
        ("א  ב\u{200d}\u{200d}\na", 12, 16., 4..12), ("א  ב\u{200d}\u{200d}\na", 7, 32., 4..12),
        ("a\u{200d}\nא\u{200d}\n", 100, 16., 5..10),
    ] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
            "style":{"width":width,"height":64,"padding":0,"fontSize":12,"lineHeight":16}}]}).to_string();
        let data = serde_json::json!({"s":text}).to_string();
        let mut bytes = [0; 32768];
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir.as_bytes(), Some(data.as_bytes()), 1., scratch).expect("read test field");
        let laid = layout(&screen, 100., 64., &mut SingleFace(&face), scratch).expect("lay out test field");
        let field = laid.nodes.get(1).expect("input after root");
        let cells = field.cells();
        assert_eq!(inuit_layout::field_hit(text, cells, 16., 0., top), cluster.end);
        assert!(cells.iter().any(|c| (c.start..c.end) == cluster && c.top == top));
    }
    // Composition changes the glyph count, never the source byte stops.
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":100,"height":64,"padding":0,"fontSize":12,"lineHeight":16}}]}"#;
    for text in ["א\u{200d}\nÁ\u{200d}\nב", "א\u{200d}\nA\u{301}\u{200d}\nב"] {
        let data = serde_json::json!({"s":text}).to_string();
        let mut bytes = [0; 32768];
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).expect("read test field");
        let laid = layout(&screen, 100., 64., &mut SingleFace(&face), scratch).expect("lay out test field");
        let cells = laid.nodes.get(1).expect("input after root").cells();
        assert_eq!(inuit_layout::field_hit(text, cells, 16., 0., 0.), 5);
        assert_eq!(inuit_layout::field_hit(text, cells, 16., 8., 16.), text.rfind('\n').expect("second LF"));
    }
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn a_latin_ligature_keeps_both_paragraphs_visual_stops() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let font = std::fs::read(path).expect("read the Hebrew test font");
    let face = Face::new(&font, 0, 400).expect("open the Hebrew test face");
    let mut host = inuit::Host::new(font.clone(), 0).expect("open host face");
    for (text, spacing) in [
        ("ffitt\nגד", 0.), ("fi\n\nאב", 0.), ("Afi\nגד", 0.),
        ("fi\u{200d}\nאב\u{200d}\na", 1.5), ("אב\u{200d}\noffi\u{200d}\na", 1.5),
        ("fi\u{200d}\u{200d}\nאב\u{200d}\na", 1.5), ("אב\u{200d}\u{200d}\nxfi\u{200d}\u{200d}\u{200d}\na", 1.5),
    ] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
            "style":{"height":128,"padding":0,"fontSize":12,"lineHeight":16,"letterSpacing":spacing}}]}).to_string();
        let ir = ir.as_bytes();
        let data = serde_json::json!({"s":text}).to_string();
        for width in [10., 19., 27.] {
            let frame = host.frame(ir, data.as_bytes(), width, 128., 1.).expect("shape host field");
            let mut bytes = [0; 32768];
            let scratch = &mut Scratch::new(&mut bytes);
            let screen = read_view_ir(ir, Some(data.as_bytes()), 1., scratch).expect("read test field");
            let laid = layout(&screen, width, 128., &mut SingleFace(&face), scratch).expect("lay out test field");
            let field = laid.nodes.get(1).expect("input after root");
            assert_eq!(field.cells(), frame.layout.nodes.get(1).expect("host input").cells(), "{text:?} at {width}");
        }
    }
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn mixed_field_clicks_match_shaped_stops() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let data = std::fs::read(path).unwrap();
    let face = Face::new(&data, 0, 400).unwrap();
    for spacing in [1.5, 2.] {
        compare_clicks(&face, spacing);
    }
}

fn compare_clicks(face: &Face<'_>, spacing: f32) {
    let ir = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"s","style":{"fontSize":20,"letterSpacing":spacing}}]}).to_string();
    for text in ["אב ffi", "ffl אב", "אב office", "אב fi", "fi אב", "AV אבג", "א fly", "A א B", "אב AV גד", "fi אב גד fly", "אב fi AV גד",
        "אב  fi   AV גד", "fi  אב   גד fly", "אבfi", "AVאב", "AאבB", "אבffiגד", "אAVב fly",
        "אבfi ", " אבfi", "  אב ffi  ", "fiאב  ", " fi אב ",
        "A אב 12 גד B", "אב 123 Space", "Aאב12", "אב1A2גד3B", "12 אב fi", "fi 1 אב 23 ",
        "אב 12", "12 אב", "אב12גד", "אב 12 34", "א1 ffiA", "א1ffiA", "אב 12 office",
        "אב 12.3 A", "A אב 1,234", "אב, A", "A, אב", "אב 12.3", "אב.גד", "אב", "A א 1..3",
        "אב -12.3 A", "A אב +42", "אב 4-5", "אב 3+4", "אב $12.30", "A אב 20% B",
        "אב #42", "A אב $$12%% B", "אב $ A", "A אב 1-+2", "A אב $ 42", "אב 12% A",
        "אב ₪12.30", "A אב 12€ B", "אב £$2%", "אב 4−5", "A אב −12", "אב ₪ € A",
        "אa\u{200f}b", "אA\u{200e}V", "אA\u{200b}V", "אa\u{200d}B", "אf\u{200c}i", "אa\tB",
        "אa\u{301}\u{200f}b", "אa\u{5b0}\u{200d}B", "אa\u{301}\u{200f}", "אa\u{5b0}\u{200d}",
        "אa\u{200f}b\u{301}", "אa\u{5b0}\u{200d}B\u{301}", "אa\u{200d}q\u{323}", "אa\u{200b}i\u{308}",
        "אa\u{200b}\u{200d}a\u{300}", "אA\u{200f}\u{200d}i\u{308}", "אf\u{200c}\u{200b}i\u{301}",
        "אA\u{200b}\u{2060}V", "אf\u{200b}\u{200d}fi", "א\u{200f}\u{200d}B",
        "\u{200c}\u{200d}aא", "אa\u{200b}\u{200d}", "אf\u{200d}\u{200d}i",
        "א\u{200b}a", "א\u{200d}b", "א\u{200f}a", "אa\u{61c}b",
        "אf\u{200b}i", "אf\u{200d}i", "אf\u{200e}i", "אf\u{200f}i", "אf\ti",
        "אf\u{200d}f", "אf\u{200b}l", "אt\u{200e}t", "אf\u{200c}f", "אffi f\u{200b}l",
        "אf\u{200b}fi", "אff\u{200d}l", "אf\u{200b}f\u{200b}i", "אf\u{200b}ff\u{200b}l",
        "אe\u{301}", "e\u{301}אב", "אéב", "e\u{301}אבe\u{301}", "Ae\u{301}B",
        "א1oﬃ", "ﬀ אב 1", "אב ﬂ 12", "ﬃאבﬄ", "A אב ﬃ"] {
        let values = serde_json::json!({"s":text}).to_string();
        let mut bytes = vec![0; 64 * 1024];
        let mem = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(ir.as_bytes(), Some(values.as_bytes()), 1., mem).unwrap();
        let field = layout(&screen, 256., 40., &mut SingleFace(face), mem).unwrap().nodes[1];
        let runs = inuit_text::shape(face, &[], text, 20.);
        let mut stops = inuit_text::shaping::stops_spaced(text, &runs, spacing);
        for stop in &stops {
            let (x, _) = inuit_layout::field_position(text, field.cells(), 40., stop.byte);
            assert!((x - stop.x).abs() < 0.001, "{text}: {stop:?} vs {x}");
        }
        // Both sides of a trailing directional mark share a pen. A click
        // there, or midway to the next pen, prefers the earlier byte.
        stops.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.byte.cmp(&b.byte)));
        stops.dedup_by(|a, b| a.x == b.x);
        for stop in &stops {
            assert_eq!(inuit_layout::field_hit(text, field.cells(), 40., stop.x, 0.), stop.byte);
        }
        for pair in stops.windows(2) {
            let [a, b] = pair else { unreachable!() };
            let x = (a.x + b.x) * 0.5;
            let expected = match (x - a.x).total_cmp(&(b.x - x)) {
                std::cmp::Ordering::Less => a.byte,
                std::cmp::Ordering::Greater => b.byte,
                std::cmp::Ordering::Equal => a.byte.min(b.byte),
            };
            assert_eq!(inuit_layout::field_hit(text, field.cells(), 40., x, 0.), expected, "{text} at {x}");
        }
    }
}

#[test]
#[ignore = "requires DejaVu Sans with Hebrew positioning tables"]
fn marked_field_fits_one_cell_per_grapheme() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let data = std::fs::read(path).expect("read DejaVu Sans");
    let face = Face::new(&data, 0, 400).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s"}]}"#;
    let values = format!(r#"{{"s":"{}"}}"#, "שָׁ".repeat(1024));
    let mut bytes = vec![0; 512 * 1024];
    let scratch = &mut Scratch::new(&mut bytes);
    let screen = read_view_ir(ir, Some(values.as_bytes()), 1., scratch).unwrap();
    let start = scratch.used();
    let field = layout(&screen, 256., 40., &mut SingleFace(&face), scratch).unwrap().nodes[1];
    assert_eq!(field.cells().len(), 1024);
    assert_eq!(field.text.unwrap().glyphs.len(), 3072);
    let used = scratch.used() - start;
    eprintln!("marked field layout: {used} bytes");
    assert!(used <= 224 * 1024);
}

#[test]
#[ignore = "requires DejaVu Sans (INUIT_RTL_FONT)"]
fn alternating_inline_runs_fit_the_guest_arena() {
    let path = std::env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let data = std::fs::read(path).unwrap();
    let face = Face::new(&data, 0, 400).unwrap();
    let values = serde_json::json!({"a":"א1".repeat(1024),"b":"גד"}).to_string();
    let mut bytes = vec![0; 256 * 1024];
    for clamp in [0, 1] {
        let view = serde_json::json!({"version":7,"root":[{"kind":"text","style":{"lineClamp":clamp},"parts":[
            {"kind":"expr","value":"a","link":"one","onClick":"/one"},
            {"kind":"expr","value":"b","link":"two","onClick":"/two"}]}]}).to_string();
        let scratch = &mut Scratch::new(&mut bytes);
        let screen = read_view_ir(view.as_bytes(), Some(values.as_bytes()), 1., scratch).unwrap();
        let label = layout(&screen, 100000., 50., &mut SingleFace(&face), scratch).unwrap().nodes[1];
        assert_eq!(label.cells().len(), 2049);
        assert_eq!(label.cells().last().unwrap().span, 1);
    }
}
