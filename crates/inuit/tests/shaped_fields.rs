use inuit::{Fields, Host};
use inuit_core::edit::Move;
use inuit_window::{Input, Key};
use serde_json::json;

#[path = "../../inuit-text/tests/common/subset.rs"]
mod subset;

const IR: &[u8] =
    br#"{"version":7,"root":[{"kind":"input","bind":"query","style":{"fontSize":32,"width":240,"height":60}}]}"#;

#[test]
fn omitted_runs_do_not_reserve_stops_for_the_missing_text() {
    let font = subset::ascii_from(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"), b'!');
    let face = inuit_text::Face::new(&font, 0, 400).unwrap();
    assert_eq!(face.glyph(' '), 0);
    // Without a space glyph HarfRust removes an entire run of zero-width spaces.
    let stops = |s: &str| {
        let runs = inuit_text::shape(&face, &[], s, 18.);
        inuit_text::shaping::stops(s, &runs)
    };
    let gap = "\u{200b}".repeat(2730);
    for (before, after) in [("", ""), ("A\n", ""), ("", "\nA"), ("A\n", "\nB")] {
        let result = stops(&format!("{before}{gap}{after}"));
        assert_eq!(result.len(), before.len() + after.len() + 1);
        assert_eq!(result.capacity(), stops(&format!("{before}\u{200b}{after}")).capacity());
    }
    // Many covered bytes can still represent just one grapheme.
    let marks = "\u{301}".repeat(1024);
    for separator in ['\n', '\t'] {
        let prefix = format!("A{marks}{separator}");
        let suffix = format!("{separator}A{marks}");
        for (before, after) in [(prefix.as_str(), ""), ("", suffix.as_str())] {
            let result = stops(&format!("{before}{gap}{after}"));
            assert_eq!(result.len(), 3);
            assert_eq!(result.capacity(), stops(&format!("{before}\u{200b}{after}")).capacity());
        }
    }
}

#[test]
fn a_clamped_field_does_not_assign_hidden_letters_to_the_ellipsis() {
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let face = inuit_text::Face::new(font, 0, 400).unwrap();
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let data = json!({"s":"אבג"}).to_string();
    for width in [12, 36, 12] {
        let ir = json!({"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
            "style":{"width":width,"height":48,"fontSize":20,"padding":0,"lineClamp":1}}]}).to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 100., 48., 1.).unwrap();
        let field = frame.layout.nodes[1];
        let mut bytes = [0; 8192];
        let shaped = inuit_text::shaping::inline(&mut (&face, &[][..]), frame.screen.node(1).unwrap(),
            width as f32, &mut inuit_core::scratch::Scratch::new(&mut bytes)).unwrap();
        if width == 12 {
            assert_eq!(shaped.glyphs[0].glyph, face.glyph('…'));
            assert!(shaped.cells().is_empty());
        } else {
            assert_eq!(shaped.cells().len(), 3);
        }
        assert_eq!(field.cells().len(), shaped.cells().len());
    }
}

#[test]
fn three_literal_dots_are_selectable_but_three_fallback_dots_are_not() {
    let original = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = inuit_text::Face::new(original, 0, 400).unwrap();
    let mut host = Host::new(subset::ascii(original), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"width":18,"height":32,"fontSize":20,"padding":0,"lineClamp":1}}]}"#;
    for (text, stops) in [("...", 3), ("WWWWWWWW", 0)] {
        let data = json!({"s":text}).to_string();
        let frame = host.frame(ir, data.as_bytes(), 18., 32., 1.).unwrap();
        let field = frame.layout.nodes[1];
        let glyphs = field.text.unwrap().glyphs;
        assert_eq!(glyphs.len(), 3);
        assert!(glyphs.iter().all(|g| g.glyph == face.glyph('.')));
        assert_eq!(field.cells().len(), stops, "{text}");
    }
}

#[test]
fn hebrew_rows_keep_visual_order_without_an_ellipsis_glyph() {
    let font = subset::ascii(include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf"));
    let face = inuit_text::Face::new(&font, 0, 400).unwrap();
    let mut host = Host::new(font.clone(), 0).unwrap();
    let data = json!({"s":"שמייםארוכים","inuit":{"fields":{"#0":{"caret":4,"anchor":2}}}}).to_string();
    for width in [25, 48, 120] {
        let ir = json!({"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
            "style":{"width":width,"height":72,"fontSize":20,"fontWeight":600,"fontWidth":83,
                "padding":0,"lineHeight":24,"letterSpacing":2,"lineClamp":2}}]}).to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), width as f32, 72., 1.).unwrap();
        let mut bytes = [0; 32768];
        let plain = inuit_layout::layout(&frame.screen, width as f32, 72., &mut inuit_text::SingleFace(&face),
            &mut inuit_core::scratch::Scratch::new(&mut bytes)).unwrap();
        let (guest, host) = (plain.nodes[1], frame.layout.nodes[1]);
        assert_eq!(guest.cells(), host.cells());
        assert_eq!(guest.text.unwrap().glyphs, host.text.unwrap().glyphs);
        assert_eq!(guest.caret, host.caret);
    }
}

#[test]
fn a_joined_accent_keeps_its_latin_stop_after_a_hebrew_prefix() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let face = inuit_text::Face::new(font, 0, 400).unwrap();
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let word = "אa\u{200d}\u{301}b";
    for (text, width, gap, clamp) in [
        (word, 15, 0, 0), (word, 20, -3, 0), (word, 64, 2, 0),
        ("אa\u{200d}\u{301}\u{302}b", 64, 2, 0),
        ("אa\u{200d}\u{301}\u{302}b", 20, -3, 2),
    ] {
        let data = json!({"s":text,"inuit":{"fields":{"#0":{"caret":text.len(),"anchor":0}}}}).to_string();
        let ir = json!({"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
            "style":{"width":width,"height":72,"fontSize":20,"padding":0,"lineHeight":24,"letterSpacing":gap,"lineClamp":clamp}}]}).to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), width as f32, 72., 1.).unwrap();
        let mut bytes = [0; 32768];
        let plain = inuit_layout::layout(&frame.screen, width as f32, 72., &mut inuit_text::SingleFace(&face),
            &mut inuit_core::scratch::Scratch::new(&mut bytes)).unwrap();
        let (guest, host) = (plain.nodes[1], frame.layout.nodes[1]);
        assert_eq!(guest.caret, host.caret);
        for top in [0., 24., 48.] {
            for x in 0..width {
                let hit = |cells: &[inuit_text::Cell]| inuit_layout::field_hit(text, cells, 24., x as f32, top);
                assert_eq!(hit(guest.cells()), hit(host.cells()), "{width} at {x},{top}");
            }
        }
    }
}

#[test]
fn a_full_row_keeps_its_caret_without_rewrapping_the_text() {
    let font = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    // Three 12-point advances fit exactly. Two 26-point rows scroll up by 2.
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,"style":{"fontSize":20,"width":36,"paddingHorizontal":0}}]}"#;
    for (text, byte, x, y) in [
        ("abc", 3, 35., 0.),
        ("abc\n", 3, 35., 0.),
        ("abc\n", 4, 0., 24.),
        ("abce\u{301}", 3, 0., 24.),
        ("abce\u{301}", 6, 12., 24.),
    ] {
        let data = json!({"s":text,"inuit":{"fields":{"#0":{"caret":byte}}}}).to_string();
        for scale in [1., 2.] {
            let frame = host.frame(ir, data.as_bytes(), 36., 50., scale).unwrap();
            let caret = frame.layout.nodes[1].caret.unwrap();
            assert_eq!(caret.x, caret.anchor_x);
            assert_eq!(inuit::caret_rect(&frame), Some((x * scale, y * scale, scale, 26. * scale)), "{text:?} at {byte}");
        }
    }
}

fn tap_and_step(font: &[u8], text: &str, from_right: bool, byte: usize, next: usize) {
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let mut fields = Fields::new();
    let mut context = json!({"query":text});
    let data = context.to_string();
    let frame = host.frame(IR, data.as_bytes(), 240., 60., 1.).unwrap();
    let input = frame.layout.nodes[1];
    let laid = input.text.unwrap();
    let x = if from_right {
        let edge = input.rect.x + input.rect.w - frame.screen.nodes[1].style.padding.right;
        assert!((input.text_origin.0 + laid.width - edge).abs() < 0.01);
        input.text_origin.0 + laid.glyphs[1].x - 1.
    } else {
        input.text_origin.0 + 1.
    };
    assert!(fields.focus(&frame, x, 20.));
    fields.bind(&mut context);
    assert_eq!(context["inuit"]["fields"]["#0"]["caret"], byte);
    let to = if from_right { Move::Backward } else { Move::Forward };
    fields.apply(&Input::Key(Key::Move { to, extend: true })).unwrap();
    fields.bind(&mut context);
    let selection = &context["inuit"]["fields"]["#0"];
    assert_eq!(selection["anchor"], byte);
    assert_eq!(selection["caret"], next);
    let data = context.to_string();
    let frame = host.frame(IR, data.as_bytes(), 240., 60., 1.).unwrap();
    let node = frame.layout.nodes[1];
    let caret = node.caret.unwrap();
    assert_eq!(caret.x < caret.anchor_x, from_right);
    let expected = if from_right {
        0.
    } else {
        node.text.unwrap().glyphs.last().unwrap().x
    };
    assert!((caret.x - node.text_origin.0 - expected).abs() < 0.01);
}

#[test]
fn left_moves_from_bet_to_the_end() {
    let Ok(font) = std::fs::read("/System/Library/Fonts/SFHebrew.ttf") else {
        eprintln!("Skipping Hebrew: SFHebrew.ttf not installed");
        return;
    };
    tap_and_step(&font, "אב", true, 2, 4);
}

#[test]
fn right_moves_over_the_base_and_its_acute() {
    tap_and_step(
        include_bytes!("../../../examples/fonts/Geist-Regular.ttf"),
        "a\u{301}b",
        false,
        0,
        3,
    );
}

#[test]
fn tapping_inside_the_ligature_selects_the_second_letter() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = Host::new(font.to_vec(), 0).unwrap();
    let mut fields = Fields::new();
    let frame = host.frame(IR, br#"{"query":"fi"}"#, 240., 60., 1.).unwrap();
    let input = frame.layout.nodes[1];
    let line = input.text.unwrap();
    assert_eq!(line.glyphs.len(), 1);
    assert!(fields.focus(&frame, input.text_origin.0 + line.width * 0.5, 20.));
    let change = fields.apply(&Input::Text("!".into())).unwrap().unwrap();
    assert_eq!(change.value, "f!i");
}
