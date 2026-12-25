//! Compares the colours of `inaug/scene/color.in` through C with `inuit_core::color`.

use inuit_core::color::{alpha, from_hex, rgba};
use inuit_inaug::Color;

const BYTES: &[u8; 15] = b"#079afAFgz/: \x80\xff";

#[test]
fn pressed_background_rounds_each_channel_and_preserves_nonzero_alpha() {
    for a in 0..=255u8 {
        for v in 0..=255u8 {
            let [r, g, b] = [v, !v, v.rotate_left(3)];
            let shade = |c| (f64::from(c) * 0.88).round() as u8;
            let expected = if a == 0 { rgba(0, 0, 0, 38) } else { rgba(shade(r), shade(g), shade(b), a) };
            assert_eq!(inuit_inaug::pressed_ink(rgba(r, g, b, a)), expected);
        }
    }
}

#[test]
fn field_ink_keeps_rgb_and_a_minimum_alpha() {
    for a in 0..=255u8 {
        for [r, g, b] in [[0, 0, 0], [255, 255, 255], [a, 71, !a]] {
            let ink = rgba(r, g, b, a);
            assert_eq!(inuit_inaug::field_ink(ink, false), rgba(r, g, b, (a / 2).max(1)));
            assert_eq!(inuit_inaug::field_ink(ink, true), rgba(r, g, b, (a / 4).max(1)));
        }
    }
}

#[test]
fn glyph_opacity_rounds_each_alpha_and_preserves_rgb() {
    for opacity in 0..=255u8 {
        // Each alpha appears in both halves of a pair, followed by one odd pixel.
        let mut bytes = [0xa5; 1 + 513 * 4 + 2];
        for (a, pair) in (0..=255u8).zip(bytes[1..].chunks_exact_mut(8)) {
            pair.copy_from_slice(&[a, 0x45, !a, a, !a, 0x32, a, !a]);
        }
        bytes[513 * 4] = 173;
        let mut expected = bytes;
        for pixel in expected[1..].chunks_exact_mut(4) {
            pixel[3] = (f64::from(pixel[3]) * f64::from(opacity) / 255.).round() as u8;
        }
        inuit_inaug::fade_rgba(&mut bytes[1..], opacity);
        assert_eq!(bytes, expected, "opacity {opacity}");
    }
}

#[test]
fn svg_opacity_clears_only_positive_alphas_that_round_away() {
    for n in [255, 16_383, 16_384, 16_399] {
        let mut source = vec![0xa5; 1 + n * 4 + 3];
        for (i, p) in source[1..].chunks_exact_mut(4).enumerate() {
            p[3] = i as u8;
        }
        for opacity in [0., 0.5 / 255., 0.5f64.next_down(), 0.5, 0.5f64.next_up(), 1.] {
            let mut expected = source.clone();
            for p in expected[1..].chunks_exact_mut(4) {
                let scaled = f64::from(p[3]) * opacity;
                if p[3] != 0 && scaled < 0.5 {
                    p.fill(0);
                } else {
                    p[3] = (scaled + 0.5) as u8;
                }
            }
            let mut actual = source.clone();
            inuit_inaug::svg_opacity(&mut actual[1..], opacity);
            assert!(actual == expected, "{n} pixels, opacity {opacity}");
        }
    }
}

fn compare_alpha(inaug: &Color, color: u32) {
    let found = unsafe { (inaug.alpha)(color.into()) };
    assert_eq!(found, i64::from(alpha(color)), "alpha of {color:#010x}");
}

fn compare_channels(inaug: &Color) -> usize {
    let mut cases = 0;
    for others in [[0; 3], [255; 3], [1; 3], [128; 3], [254; 3], [1, 128, 254]] {
        let [x, y, z] = others;
        for v in 0..=255 {
            for [r, g, b, a] in [[v, x, y, z], [x, v, y, z], [x, y, v, z], [x, y, z, v]] {
                let expected = rgba(r, g, b, a);
                let found = unsafe { (inaug.rgba)(r.into(), g.into(), b.into(), a.into()) };
                assert_eq!(found, i64::from(expected), "rgba({r}, {g}, {b}, {a})");
                compare_alpha(inaug, expected);
                cases += 1;
            }
        }
    }
    cases
}

fn compare_text(inaug: &Color, text: &[u8], offset: usize) {
    // All valid notations are ASCII. Invalid UTF-8 cannot name a colour.
    let expected = std::str::from_utf8(text).ok().and_then(from_hex);
    // Leave room for the aligned word on either side of the text and try
    // all eight starting positions across successive cases.
    let mut room = [0xa5; 7 + 7 + 12 + 7];
    let start = 7 + offset;
    room[start..start + text.len()].copy_from_slice(text);
    let found = unsafe { (inaug.from_hex)(room.as_ptr().add(start), text.len()) };
    assert_eq!(found, expected.map_or(-1, i64::from), "from_hex({text:?}) at offset {offset}");
    if let Some(color) = expected {
        compare_alpha(inaug, color);
    }
}

fn short_texts(text: &mut Vec<u8>, check: &mut impl FnMut(&[u8])) {
    check(text);
    if text.len() < 4 {
        for &byte in BYTES {
            text.push(byte);
            short_texts(text, check);
            text.pop();
        }
    }
}

fn hex_edits(check: &mut impl FnMut(&[u8])) {
    for notation in ["#abc", "#abcd", "#abcdef", "#abcdef80", "#ffffffff"] {
        for spelling in [notation.to_owned(), notation.to_ascii_uppercase()] {
            let mut text = spelling.into_bytes();
            check(&text);
            for at in 0..text.len() {
                let original = text.remove(at);
                check(&text);
                text.insert(at, original);
                for &byte in BYTES {
                    text[at] = byte;
                    check(&text);
                }
                text[at] = original;
            }
            for at in 0..=text.len() {
                for &byte in BYTES {
                    text.insert(at, byte);
                    check(&text);
                    text.remove(at);
                }
            }
        }
    }
}

fn transparent(check: &mut impl FnMut(&[u8])) {
    for mask in 0..(1 << 11) {
        let mut text = *b"transparent";
        for (at, letter) in text.iter_mut().enumerate() {
            if mask & (1 << at) != 0 {
                letter.make_ascii_uppercase();
            }
        }
        check(&text);
        for at in 0..text.len() {
            let original = text[at];
            for &byte in BYTES {
                text[at] = byte;
                check(&text);
            }
            text[at] = original;
        }
    }
}

fn random_texts(check: &mut impl FnMut(&[u8])) {
    let mut seed = 0x7f31_4b29_u32;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize
    };
    for case in 0..100_000 {
        let mut text = [0; 12];
        let len = next() % 13;
        for byte in &mut text[..len] {
            *byte = if case % 2 == 0 { BYTES[next() % BYTES.len()] } else { next() as u8 };
        }
        check(&text[..len]);
    }
}

#[test]
fn blur_scale_rounds_every_possible_channel_sum() {
    for radius in 0..=64 {
        let scale = inuit_inaug::blur_scale(radius);
        let width = 2 * radius + 1;
        for sum in 0..=255 * width {
            let biased = sum + radius;
            assert_eq!((biased * scale) >> 23, biased / width, "radius {radius}, sum {sum}");
        }
    }
}

#[test]
fn colours_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::color() else {
        println!("inauguration: the library of inaug/scene/color.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };

    let channels = compare_channels(inaug);
    let mut texts = 0usize;
    let mut check = |text: &[u8]| {
        compare_text(inaug, text, texts % 8);
        texts += 1;
    };
    short_texts(&mut Vec::with_capacity(4), &mut check);
    hex_edits(&mut check);
    transparent(&mut check);
    random_texts(&mut check);
    println!("{} colour cases compared: {channels} channel sets and {texts} texts.", channels + texts);
}
