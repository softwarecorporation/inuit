#![cfg(feature = "shaping")]

use inuit_core::scratch::Scratch;
use inuit_text::{
    Face, layout, layout_with_fallbacks,
    shaping::{Runs, shape, stops, visual_bytes},
};
use serde_json::Value;

const GEIST: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");

#[test]
fn a_separator_that_does_not_fit_stays_with_the_previous_word() {
    let primary = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let face = Face::new(primary, 0, 400).unwrap();
    let other = [Face::new(GEIST, 0, 400).unwrap()];
    let room = face.advance(face.glyph('W')) * 32.;
    let mut arena = [0; 8192];
    let scratch = &mut Scratch::new(&mut arena);
    // Only the fallback covers both q and the combining dot below.
    let text = "W q\u{323}";
    let runs = inuit_text::shape(&face, &other, text, 32.);
    assert_eq!(stops(text, &runs).iter().map(|s| s.byte).collect::<Vec<_>>(), [0, 1, 2, 5]);
    let wrapped = layout_with_fallbacks(&face, &other, text, 32., room, scratch).unwrap();
    let explicit = layout_with_fallbacks(&face, &other, "W\nq\u{323}", 32., room, scratch).unwrap();
    assert_eq!(wrapped.lines, 2);
    assert!(wrapped.glyphs[1..].iter().all(|g| g.fallback == 1));
    assert_eq!(wrapped.glyphs, explicit.glyphs);
    let wide = layout(&face, "W W", 32., room, scratch).unwrap();
    assert_eq!(wide.lines, 2);
}

#[test]
fn shared_variable_face_shapes_edits_like_a_fresh_face() {
    use inuit_core::tree::FontAxes;

    fn send_sync<T: Send + Sync>() {}
    send_sync::<Face<'_>>();
    let bytes = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let axes = FontAxes { width: Some(75 << 16), ..Default::default() };
    let new_face = || Face::with_axes(bytes, 0, 700, axes).unwrap();
    let face = new_face();
    std::thread::scope(|scope| {
        for (px, first) in [(12., "1000"), (27., "مرحبا 123 ABC"), (18., "שלום 123 ABC"), (16., "Ελλάδα")] {
            let face = &face;
            scope.spawn(move || {
                for text in [first, "A000", "123", "AV office", "אב", "مرحبا 124 ABC", "שלום 124 ABC", "B000", "Ελλάδα", "Привет"] {
                    let edited = inuit_text::shape(face, &[], text, px);
                    let fresh = inuit_text::shape(&new_face(), &[], text, px);
                    let metrics = |g: &inuit_text::shaping::Glyph| (g.id, g.advance, g.dx, g.dy);
                    assert!(edited.glyphs.iter().map(metrics).eq(fresh.glyphs.iter().map(metrics)), "{text}");
                    let cluster = |c: &inuit_text::shaping::Cluster| (c.bytes.clone(), c.glyphs.clone(), c.advance);
                    assert!(edited.clusters.iter().map(cluster).eq(fresh.clusters.iter().map(cluster)), "{text}");
                }
            });
        }
    });
}

#[test]
fn clamped_text_fits_without_placing_the_hidden_paragraph() {
    let face = Face::new(GEIST, 0, 400).unwrap();
    let text = format!("One\nTwo\n{}", "W".repeat(1024));
    let runs = inuit_text::shape(&face, &[], &text, 18.);
    let mut arena = [0; 28 * 1024];
    let label = inuit_text::shaping::layout_runs(&face, &[], &text, 18., 120., None, 2, &runs,
        &mut Scratch::new(&mut arena)).unwrap();
    assert_eq!(label.lines, 2);
    assert!(label.glyphs.iter().map(|g| g.glyph).eq("OneTwo…".chars().map(|ch| face.glyph(ch))));
    assert!(label.min_width > 1024. * 10.);
}

fn read(path: &str) -> Option<Vec<u8>> {
    let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(path);
    match std::fs::read(file) {
        Ok(data) => Some(data),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound && path.starts_with("/System/") => {
            eprintln!("Skipping {path}: font not installed");
            None
        }
        Err(e) => panic!("{path}: {e}"),
    }
}

#[test]
fn harfbuzz_clusters_positions_and_final_ink_origins() {
    for row in include_str!("../../../examples/shaping/cases.tsv").lines() {
        let parts: Vec<_> = row.split('\t').collect();
        let Some(data) = read(parts[0]) else { continue };
        let index = parts[1].parse().unwrap();
        let text = parts[2];
        let expected: Vec<Value> = serde_json::from_str(parts[3]).unwrap();
        let face = Face::new(&data, index, 400).unwrap();
        let px = ttf_parser::Face::parse(&data, index).unwrap().units_per_em() as f32;
        let mut runs = Runs::default();
        shape(&face, &[], text, px, &mut runs);
        let mut arena = [0; 16384];
        let line = layout(&face, text, px, f32::INFINITY, &mut Scratch::new(&mut arena)).unwrap();
        assert_eq!(line.glyphs.len(), expected.len(), "{text}");
        assert_eq!(runs.glyphs.len(), expected.len(), "{text}");
        let mut pen = 0.;
        for (i, hb) in expected.iter().enumerate() {
            let g = runs.glyphs[i];
            let placed = line.glyphs[i];
            let c = runs.clusters.iter().find(|c| c.glyphs.contains(&i)).unwrap();
            assert_eq!(c.bytes.start, hb["cl"].as_u64().unwrap() as usize, "{text} #{i}");
            assert_eq!(g.id, hb["g"].as_u64().unwrap() as u16, "{text} #{i}");
            assert_eq!(placed.glyph, g.id);
            let value = |key: &str| hb[key].as_f64().unwrap() as f32;
            let close = |a: f32, b: f32| assert!((a - b).abs() < 0.01, "{text} #{i}: {a} != {b}");
            close(g.dx, value("dx"));
            close(g.dy, value("dy"));
            close(g.advance, value("ax"));
            close(0., value("ay"));
            close(placed.x, pen + value("dx"));
            close(placed.baseline, face.ascent() * px - value("dy"));
            pen += value("ax");
        }
        assert!((line.width - pen).abs() < 0.01);
        for (at, _) in text.char_indices() {
            assert_eq!(runs.clusters.iter().filter(|c| c.bytes.contains(&at)).count(), 1);
        }
        eprintln!("{text}: {} matched glyphs", expected.len());
    }
}

#[test]
fn one_ligature_has_one_width_and_two_letters() {
    let face = Face::new(GEIST, 0, 400).unwrap();
    let mut runs = Runs::default();
    shape(&face, &[], "fi", 1000., &mut runs);
    assert_eq!(runs.glyphs.len(), 1);
    assert_eq!(runs.clusters[0].bytes, 0..2);
    let mut arena = [0; 1024];
    let line = layout(&face, "fi", 1000., 300., &mut Scratch::new(&mut arena)).unwrap();
    assert_eq!((line.lines, line.glyphs.len()), (1, 1));
    assert!((line.width - 599.).abs() < 0.01);
    assert!((stops("fi", &runs)[1].x - 299.5).abs() < 0.01);
}

#[test]
fn mixed_numbers_and_fallback_letters_keep_their_visual_order() {
    let Some(data) = read("/System/Library/Fonts/SFHebrew.ttf") else {
        return;
    };
    let face = Face::new(GEIST, 0, 400).unwrap();
    let other = [Face::new(&data, 0, 400).unwrap()];
    for (logical, visual) in [("A אב 12 B", "A12באB"), ("אב 12 A", "A12בא")] {
        let mut arena = [0; 4096];
        let line = layout_with_fallbacks(&face, &other, logical, 20., 500., &mut Scratch::new(&mut arena)).unwrap();
        let ids: Vec<_> = line.glyphs.iter().map(|g| (g.fallback, g.glyph)).collect();
        assert_eq!(
            ids,
            visual
                .chars()
                .map(|ch| if ch.is_ascii() {
                    (0, face.glyph(ch))
                } else {
                    (1, other[0].glyph(ch))
                })
                .collect::<Vec<_>>()
        );
        let mut runs = Runs::default();
        shape(&face, &other, logical, 20., &mut runs);
        let stops = stops(logical, &runs);
        let positions: Vec<_> = visual_bytes(logical)
            .iter()
            .map(|byte| stops.iter().find(|s| s.byte == *byte).unwrap().x)
            .collect();
        assert!(positions.windows(2).all(|p| p[0] < p[1]), "{positions:?}");
    }
}

#[test]
fn arabic_initial_medial_final_and_isolated_forms_follow_line_breaks() {
    let Some(data) = read("/System/Library/Fonts/SFArabic.ttf") else {
        return;
    };
    let face = Face::new(&data, 0, 400).unwrap();
    let mut arena = [0; 8192];
    let mut scratch = Scratch::new(&mut arena);
    let joined = layout(&face, "سسس", 30., 500., &mut scratch).unwrap();
    let isolated = layout(&face, "س", 30., 500., &mut scratch).unwrap();
    let split = layout(&face, "سسس", 30., 1., &mut scratch).unwrap();
    assert_eq!(split.lines, 3);
    assert_eq!(joined.glyphs.len(), 3);
    let mut forms = std::collections::BTreeSet::new();
    forms.insert(isolated.glyphs[0].glyph);
    for g in joined.glyphs {
        assert!(forms.insert(g.glyph));
    }
    assert!(split.glyphs.iter().all(|g| g.glyph == isolated.glyphs[0].glyph));
    let primary = Face::new(GEIST, 0, 400).unwrap();
    let fallback = layout_with_fallbacks(&primary, &[face], "سسس", 30., 500., &mut scratch).unwrap();
    assert_eq!(fallback.glyphs.len(), joined.glyphs.len());
    for (actual, expected) in fallback.glyphs.iter().zip(joined.glyphs) {
        assert_eq!(
            (actual.fallback, actual.glyph, actual.x),
            (1, expected.glyph, expected.x)
        );
    }
}
