use inuit_core::scratch::Scratch;
use inuit_layout::layout;
use inuit_text::{Face, SingleFace};

#[test]
#[ignore = "requires Lato Regular (INUIT_LATO_FONT)"]
fn kerned_spaces_keep_the_next_paragraph_aligned_across_wraps() {
    let font = std::fs::read(std::env::var_os("INUIT_LATO_FONT").expect("set INUIT_LATO_FONT")).expect("read font");
    let face = Face::new(&font, 0, 400).expect("open font");
    let mut host = inuit::Host::new(font.clone(), 0).expect("open host font");
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"s","multiline":true,
        "style":{"height":128,"padding":0,"fontSize":12,"lineHeight":16}}]}"#;
    for (text, widths) in [
        ("ff fi\nגד", [17., 18., 19.]),
        ("ff A\nגד", [17., 18., 19.]),
        ("fff\nגד", [17., 18., 19.]),
        ("fff\nגד\nff A", [17., 18., 19.]),
        // The Hebrew letters both use the missing glyph, on one or two rows.
        ("ffi\nגד", [12.746f32.next_down(), 12.746, 12.746f32.next_up()]),
        // The space can also wrap after a single, unjoined letter.
        ("A \nגד", [8., 9., 10.]),
        // One float below the fit boundary the space wraps alone before LF.
        ("ff \nגד", [10.826f32.next_down(), 10.826, 10.826f32.next_up()]),
        ("fff\nff \nגד\nff A", [10.826f32.next_down(), 10.826, 10.826f32.next_up()]),
    ] {
        let data = serde_json::json!({"s":text}).to_string();
        for width in widths {
            let frame = host.frame(ir, data.as_bytes(), width, 128., 1.).expect("shape host field");
            let mut bytes = [0; 32768];
            let guest = layout(&frame.screen, width, 128., &mut SingleFace(&face), &mut Scratch::new(&mut bytes)).expect("layout");
            let actual = guest.nodes[1];
            let expected = frame.layout.nodes[1];
            assert_eq!(actual.cells(), expected.cells(), "{text:?} at {width}");
            assert_eq!(actual.text.unwrap().glyphs, expected.text.unwrap().glyphs, "{text:?} at {width}");
        }
    }
}
