use inuit::{BorrowedHost, Frame, Host};
use inuit_scene::op;

const SANS: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const BOLD: &[u8] = include_bytes!("../../../examples/fonts/Geist-Bold.ttf");
// The serif slot takes any face. The mono fixture makes a wrong advance easy to spot.
const SERIF: &[u8] = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");

// Compare the rasterized glyphs, not their locations in each host's atlas.
fn masks(frame: &Frame<'_>) -> Vec<Vec<u8>> {
    frame
        .records
        .iter()
        .filter(|r| r.operation() == op::BLIT)
        .map(|r| {
            let page = frame.pages[r.extra as usize];
            let [x, y, w, h] = r.detail.map(|n| n as usize);
            let mut pixels = Vec::new();
            for row in y..y + h {
                let start = row * page.width as usize + x;
                pixels.extend_from_slice(&page.pixels[start..start + w]);
            }
            pixels
        })
        .collect()
}

#[test]
fn same_word_uses_each_family_in_blocks_and_inline() {
    compare_families(SERIF);
}

#[test]
fn installed_times_matches_a_times_only_host() {
    let Ok(times) = std::fs::read("/System/Library/Fonts/Supplemental/Times New Roman.ttf") else {
        eprintln!("Skipping Times New Roman: font not installed");
        return;
    };
    compare_families(&times);
}

#[test]
fn static_serif_uses_its_bold_face_or_regular_fallback() {
    compare_serif_weights(SANS, None);
    compare_serif_weights(SANS, Some(BOLD));
}

#[test]
fn variable_serif_ignores_a_separate_bold_face() {
    compare_serif_weights(SERIF, None);
    compare_serif_weights(SERIF, Some(BOLD));
}

#[test]
fn installed_georgia_matches_a_georgia_only_host() {
    let (Ok(regular), Ok(bold)) = (
        std::fs::read("/System/Library/Fonts/Supplemental/Georgia.ttf"),
        std::fs::read("/System/Library/Fonts/Supplemental/Georgia Bold.ttf"),
    ) else {
        eprintln!("Skipping Georgia: regular or bold font not installed");
        return;
    };
    compare_serif_weights(&regular, None);
    compare_serif_weights(&regular, Some(&bold));
}

fn compare_serif_weights(regular: &[u8], bold: Option<&[u8]>) {
    let source = r#"vstack
  span font-serif text-[24px] w-[54px]
    "AViiii"
  span font-serif font-bold text-[24px] w-[54px]
    "AViiii"
  p font-serif text-[24px]
    "AViiii"
    span font-bold
      "AViiii"
"#;
    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    let single = inuit_crepus::lower_for_inuit(&source.replace("font-serif", "font-sans")).unwrap();
    let check = |host: &mut BorrowedHost<'_>, reference: &mut BorrowedHost<'_>| {
        let expected = reference
            .frame(single.as_bytes(), b"{}", 400., 240., 1.)
            .unwrap();
        let frame = host.frame(ir.as_bytes(), b"{}", 400., 240., 1.).unwrap();
        let texts: Vec<_> = frame.layout.nodes.iter().filter_map(|n| n.text).collect();
        let expected_texts: Vec<_> = expected.layout.nodes.iter().filter_map(|n| n.text).collect();
        assert_eq!(texts.len(), 3);
        assert_eq!(texts, expected_texts);
        let actual = masks(&frame);
        assert!(!actual.is_empty());
        assert_eq!(actual, masks(&expected));
        actual
    };
    for owned in [false, true] {
        // Keep sans bold distinct from both static serif fixtures.
        let mut host = BorrowedHost::from_font(BOLD, 0).unwrap();
        host.borrow_bold_font(SERIF, 0).unwrap();
        host.borrow_serif_font(regular, 0).unwrap();
        let mut reference = BorrowedHost::from_font(regular, 0).unwrap();
        let before = check(&mut host, &mut reference);
        assert_eq!(before, check(&mut host, &mut reference));
        if let Some(bold) = bold {
            if owned {
                host.set_serif_bold_font(bold.to_vec(), 0).unwrap();
            } else {
                host.borrow_serif_bold_font(bold, 0).unwrap();
            }
            reference.borrow_bold_font(bold, 0).unwrap();
        }
        let after = check(&mut host, &mut reference);
        assert_eq!(after, check(&mut host, &mut reference));
    }
}

#[test]
fn missing_serif_letters_use_the_first_registered_fallback() {
    let ir = inuit_crepus::lower_for_inuit("span font-serif text-[24px] \"iiii\"\n").unwrap();
    let mut host = Host::from_font(SANS, 0).unwrap();
    host.borrow_fallback(SERIF, 0).unwrap();
    host.borrow_fallback(BOLD, 0).unwrap();
    // This public colour fixture has a private-use glyph but no Latin letters.
    host.borrow_serif_font(
        include_bytes!("../../inuit-text/tests/fixtures/colour/colr.ttf"),
        0,
    )
    .unwrap();
    let mut reference = Host::from_font(SERIF, 0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 200., 100., 1.).unwrap();
    let expected = reference
        .frame(ir.as_bytes(), b"{}", 200., 100., 1.)
        .unwrap();
    let text = frame.layout.nodes.iter().find_map(|n| n.text).unwrap();
    assert_eq!(text.glyphs.len(), 4);
    assert!(text.glyphs.iter().all(|g| g.fallback == 1));
    assert_eq!(
        text.width,
        expected
            .layout
            .nodes
            .iter()
            .find_map(|n| n.text)
            .unwrap()
            .width
    );
    assert_eq!(masks(&frame), masks(&expected));
}

fn compare_families(serif_bytes: &[u8]) {
    let source = r#"vstack
  span font-sans text-[24px]
    "AViiii"
  span font-serif text-[24px]
    "AViiii"
  p text-[24px]
    "AViiii"
    span font-serif
      "AViiii"
"#;
    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    let reference =
        inuit_crepus::lower_for_inuit("vstack\n  span text-[24px]\n    \"AViiii\"\n").unwrap();
    let mut sans = Host::from_font(SANS, 0).unwrap();
    let mut serif = Host::new(serif_bytes.to_vec(), 0).unwrap();
    let mut mixed = Host::from_font(SANS, 0).unwrap();
    mixed.set_serif_font(serif_bytes.to_vec(), 0).unwrap();
    let sans = sans
        .frame(reference.as_bytes(), b"{}", 400., 160., 1.)
        .unwrap();
    let serif = serif
        .frame(reference.as_bytes(), b"{}", 400., 160., 1.)
        .unwrap();
    let frame = mixed.frame(ir.as_bytes(), b"{}", 400., 160., 1.).unwrap();
    let a = sans.layout.nodes.iter().find_map(|n| n.text).unwrap();
    let b = serif.layout.nodes.iter().find_map(|n| n.text).unwrap();
    assert_ne!(a.width, b.width);
    let texts: Vec<_> = frame.layout.nodes.iter().filter_map(|n| n.text).collect();
    assert_eq!(texts.len(), 3);
    assert_eq!(texts[0], a);
    assert_eq!(texts[1], b);
    let inline = texts[2];
    assert_eq!(inline.lines, 1);
    assert!((inline.width - a.width - b.width).abs() < 0.01);
    assert_eq!(inline.glyphs.len(), a.glyphs.len() + b.glyphs.len());
    let (left, right) = inline.glyphs.split_at(a.glyphs.len());
    for (run, expected, offset) in [(left, a, 0.), (right, b, a.width)] {
        for (actual, glyph) in run.iter().zip(expected.glyphs) {
            assert_eq!(actual.glyph, glyph.glyph);
            assert!((actual.x - offset - glyph.x).abs() < 0.01);
        }
    }
    let (sans, serif) = (masks(&sans), masks(&serif));
    assert!(!sans.is_empty() && !serif.is_empty() && sans != serif);
    let pair = [sans, serif].concat();
    let actual = masks(&frame);
    assert_eq!(actual.len(), 2 * pair.len());
    assert!(actual[..pair.len()] == pair, "block masks differ");
    assert!(actual[pair.len()..] == pair, "inline masks differ");
}

#[test]
fn registering_serif_replaces_cached_bold_sans_shaping_and_masks() {
    let source = "vstack\n  span font-serif font-bold text-[20px] w-[54px]\n    \"iiiiiiii\"\n";
    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    let single = inuit_crepus::lower_for_inuit(&source.replace("font-serif", "font-sans")).unwrap();
    let check = |host: &mut Host, font: &'static [u8], lines: u32| {
        let mut reference = Host::from_font(font, 0).unwrap();
        let expected = reference
            .frame(single.as_bytes(), b"{}", 200., 120., 1.)
            .unwrap();
        let frame = host.frame(ir.as_bytes(), b"{}", 200., 120., 1.).unwrap();
        let text = frame.layout.nodes.iter().find_map(|n| n.text).unwrap();
        assert_eq!(text.lines, lines);
        assert_eq!(
            text,
            expected.layout.nodes.iter().find_map(|n| n.text).unwrap()
        );
        let actual = masks(&frame);
        assert_eq!(actual.len(), 8);
        assert!(
            actual == masks(&expected),
            "wrong masks for {lines} line(s)"
        );
        frame.marks
    };
    let mut host = Host::from_font(SANS, 0).unwrap();
    host.borrow_bold_font(BOLD, 0).unwrap();
    let before = check(&mut host, BOLD, 1);
    host.borrow_serif_font(SERIF, 0).unwrap();
    let after = check(&mut host, SERIF, 2);
    assert_ne!(before, after, "the GPU must upload the replacement masks");
    assert!(host.set_serif_font(vec![0; 4], 0).is_err());
    assert_eq!(after, check(&mut host, SERIF, 2));
}
