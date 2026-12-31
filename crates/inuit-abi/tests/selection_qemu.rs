//! Build `cargo build --release -p inuit-abi --target x86_64-unknown-none` first.
//! Run `cargo test -p inuit-abi --test selection_qemu -- --ignored --nocapture`.
use std::{env, fs, io::Write, path::Path, process::{Command, Stdio}};

#[path = "../../inuit-text/tests/common/subset.rs"]
mod subset;

const FACE: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");

// selection.c reads pairs of NUL-terminated View IR and context documents.
fn control_cases(cases: &[(&str, &str)]) -> (Vec<u8>, Vec<u8>) {
    let mut host = inuit::Host::new(FACE.to_vec(), 0).unwrap();
    let mut input = Vec::new();
    let mut expected = Vec::new();
    for &(template, context) in cases {
        let ir = inuit_crepus::lower_for_inuit(template).unwrap();
        let frame = host.frame(ir.as_bytes(), context.as_bytes(), 96., 120., 1.).unwrap();
        assert!(frame.warnings().is_empty(), "{template}: {:?}", frame.warnings());
        expected.extend(inuit::software(&frame));
        for document in [ir.as_str(), context] {
            input.extend_from_slice(document.as_bytes());
            input.push(0);
        }
    }
    (input, expected)
}

const PROGRESS: &[(&str, &str)] = &[
    (include_str!("../../../examples/controls/progress.crepus"), "{}"),
    ("progress value=0 max=8", "{}"),
    ("<progress value={3} max={8} />", "{}"),
    ("progress value=10 max=8", "{}"),
    ("progress value={amount + 5}", r#"{"amount":25}"#),
    ("progress value=30", "{}"),
    ("progress value={amount} max={total}", r#"{"amount":3,"total":8}"#),
    ("progress value=30\n  \"{caption}\"", r#"{"caption":"Transfer"}"#),
    ("progress value=30 label=\"Transfer\"", "{}"),
];

#[test]
fn progress_fills_only_its_share_of_the_track() {
    let ir = inuit_crepus::lower_for_inuit(PROGRESS[0].0).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&ir).unwrap();
    let bar = &tree["root"][0]["children"][0];
    assert_eq!(bar["kind"], "progress");
    assert_eq!(bar["label"], "Transfer");
    let (_, pixels) = control_cases(PROGRESS);
    let frames: Vec<_> = pixels.chunks_exact(96 * 120 * 4).collect();
    let row = |i: usize| &frames[i][3 * 96 * 4..4 * 96 * 4];
    assert_ne!(row(1), row(3));
    assert_eq!(&row(2)[..36 * 4], &row(3)[..36 * 4]);
    assert_eq!(&row(2)[36 * 4..], &row(1)[36 * 4..]);
    assert_eq!(row(4), row(5));
    assert_eq!(row(6), row(2));
    assert!(frames[7] == frames[8]);
    let lower = inuit_crepus::lower_for_inuit;
    assert_eq!(lower("progress value={(25)}").unwrap(), lower("progress value=25").unwrap());
    assert!(lower("progress value=\"oops\"").unwrap_err().to_string().contains("value"));
    assert!(inuit_crepus::lower_for_inuit("progress bogus=1").unwrap_err().to_string().contains("bogus"));
    let mut host = inuit::Host::new(FACE.to_vec(), 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit(PROGRESS[4].0).unwrap();
    let error = host.frame(ir.as_bytes(), br#"{"amount":false}"#, 96., 32., 1.).err().unwrap();
    assert!(error.to_string().contains("value"));
    let ir = lower("progress value={amount + 5} max={total + 10}").unwrap();
    for (data, expected) in [(r#"{"amount":25,"total":70}"#, ("30", "80")), ("{}", ("0", "100"))] {
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 96., 32., 1.).unwrap();
        let bar = frame.screen.nodes.iter().filter_map(|node| node.semantics)
            .find(|semantics| semantics.role == "progressbar").unwrap();
        assert_eq!((bar.value, bar.max), expected);
    }
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn progress_matches_the_host() {
    let (input, pixels) = control_cases(PROGRESS);
    assert!(guest(FACE, &input, &["--controls"]) == pixels, "progress pixels differ");
}

const PICKER: &str = include_str!("../../../examples/controls/picker.crepus");
const PICKERS: &[(&str, &str)] = &[
    (PICKER, r#"{"mode":"matrix"}"#),
    (PICKER, r#"{"mode":"stalwart"}"#),
    ("picker bind=mode", "{}"),
    ("<picker bind=\"mode\" disabled={true}><option value=\"a\">Automatic</option></picker>", "{}"),
    ("picker bind=mode\n  option value={mode_value} label={mode_label}",
        r#"{"mode":"dynamic-mode","mode_value":"dynamic-mode","mode_label":"Dynamic"}"#),
    ("picker bind=mode\n  option value=\"dynamic-mode\" \"Dynamic\"", r#"{"mode":"dynamic-mode"}"#),
    ("picker bind=mode\n  option value={mode_value}\n    \"{mode_label}\"",
        r#"{"mode":"dynamic-mode","mode_value":"dynamic-mode","mode_label":"Dynamic"}"#),
    ("picker bind=mode\n  option\n    \"{caption}\"", r#"{"mode":"fast_i_o","caption":"Fast I/O"}"#),
];

#[test]
fn picker_selection_follows_the_model_and_taps_name_the_option() {
    let (_, pixels) = control_cases(PICKERS);
    let size = 96 * 120 * 4;
    assert_ne!(pixels[..size], pixels[size..2 * size]);
    let mut host = inuit::Host::new(FACE.to_vec(), 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit(PICKER).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&ir).unwrap();
    let picker = &tree["root"][0]["children"][0];
    assert_eq!(picker["kind"], "picker");
    assert_eq!(picker["options"][1]["value"], "stalwart");
    let frame = host.frame(ir.as_bytes(), PICKERS[0].1.as_bytes(), 320., 64., 1.).unwrap();
    let tap = inuit::tap_line(&frame, 240., 16., serde_json::Value::Null);
    assert_eq!(tap["event"], "mode");
    assert_eq!(tap["key"], "stalwart");
    let ir = inuit_crepus::lower_for_inuit(PICKERS[3].0).unwrap();
    let frame = host.frame(ir.as_bytes(), b"{}", 320., 64., 1.).unwrap();
    assert_eq!(inuit::tap_line(&frame, 40., 16., serde_json::Value::Null)["hit"], false);
    assert!(pixels[4 * size..5 * size] == pixels[5 * size..6 * size]);
    assert!(pixels[6 * size..7 * size] == pixels[5 * size..6 * size]);
    let lower = inuit_crepus::lower_for_inuit;
    assert_eq!(lower("picker\n  option value={(\"a\")} \"A\"").unwrap(), lower("picker\n  option value=\"a\" \"A\"").unwrap());
    assert!(lower("picker\n  option value={7} \"A\"").unwrap_err().to_string().contains("value"));
    let ir = inuit_crepus::lower_for_inuit(PICKERS[4].0).unwrap();
    let frame = host.frame(ir.as_bytes(), PICKERS[4].1.as_bytes(), 320., 64., 1.).unwrap();
    assert_eq!(inuit::tap_line(&frame, 40., 16., serde_json::Value::Null)["key"], "dynamic-mode");
    for source in [PICKERS[7].0, "picker bind=mode\n  option label={caption}"] {
        let ir = lower(source).unwrap();
        for (caption, expected) in [("Fast I/O", "fast_i_o"), ("  Kit---42! ", "kit_42")] {
            let context = serde_json::json!({"caption":caption, "mode":expected}).to_string();
            let frame = host.frame(ir.as_bytes(), context.as_bytes(), 320., 64., 1.).unwrap();
            assert_eq!(inuit::tap_line(&frame, 40., 16., serde_json::Value::Null)["key"], expected);
        }
    }
    assert!(inuit_crepus::lower_for_inuit("picker bogus=1").unwrap_err().to_string().contains("bogus"));
    let bad = br#"{"version":7,"root":[{"kind":"picker","options":7}]}"#;
    let error = host.frame(bad, b"{}", 320., 64., 1.).err().unwrap();
    assert!(error.to_string().contains("options"));
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn picker_matches_the_host() {
    let (input, pixels) = control_cases(PICKERS);
    assert!(guest(FACE, &input, &["--controls"]) == pixels, "picker pixels differ");
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn short_picker_reports_overflow_and_matches_visible_pixels() {
    let (template, context) = PICKERS[0];
    let ir = inuit_crepus::lower_for_inuit(template).unwrap();
    let mut host = inuit::Host::new(FACE.to_vec(), 0).unwrap();
    let frame = host.frame(ir.as_bytes(), context.as_bytes(), 96., 32., 1.).unwrap();
    assert!(frame.layout.warnings.iter().any(|w| w.kind == inuit_layout::WarningKind::Overflows));
    let input = [ir.as_bytes(), b"\0", context.as_bytes(), b"\0"].concat();
    let output = guest(FACE, &input, &["--short-controls"]);
    let (count, pixels) = output.split_at(4);
    assert_eq!(u32::from_le_bytes(count.try_into().unwrap()) as usize, frame.warnings().len());
    assert!(pixels == inuit::software(&frame), "short picker pixels differ");
}

const TABS: &str = include_str!("../../../examples/controls/tabs.crepus");
const PAGES: &[(&str, &str)] = &[
    (TABS, r#"{"page":"photos"}"#),
    (TABS, r#"{"page":"files"}"#),
    (TABS, "{}"),
    ("tabs bind=page", "{}"),
    ("<tabs bind=\"page\" disabled={true}><tab value=\"a\" label=\"Albums\" /></tabs>", "{}"),
    ("tabs bind=page disabled={locked}\n  tab value={tab_value} label={tab_label} icon={tab_icon}\n    div \"Body\"",
        r#"{"page":"files","tab_value":"files","tab_label":"Files","tab_icon":"folder","locked":false}"#),
    ("tabs bind=page\n  tab value=\"a\"\n    \"{caption}\"", r#"{"page":"a","caption":"Albums"}"#),
];

#[test]
fn tab_keys_follow_their_child_captions() {
    let ir = inuit_crepus::lower_for_inuit(r#"tabs bind=page
  tab
    "{first}"
    div "First screen"
  page
    "{second}"
    div "Second screen""#).unwrap();
    let mut host = inuit::Host::new(FACE.to_vec(), 0).unwrap();
    let data = br#"{"first":"Photos","second":"Files","page":"files"}"#;
    let frame = host.frame(ir.as_bytes(), data, 320., 144., 1.).unwrap();
    assert_eq!(inuit::tap_line(&frame, 240., 16., serde_json::Value::Null)["key"], "files");
    let panels: Vec<_> = frame.screen.nodes.iter().map(|n| n.text).filter(|t| t.ends_with(" screen")).collect();
    assert_eq!(panels, ["Second screen"]);
}

#[test]
fn tabs_draw_only_the_active_panel_and_default_to_the_first() {
    let mut host = inuit::Host::new(FACE.to_vec(), 0).unwrap();
    let ir = inuit_crepus::lower_for_inuit(TABS).unwrap();
    let tree: serde_json::Value = serde_json::from_str(&ir).unwrap();
    assert_eq!(tree["root"][0]["kind"], "tabs");
    assert_eq!(tree["root"][0]["tabs"][0]["icon"], "photo.on.rectangle");
    let lower = inuit_crepus::lower_for_inuit;
    assert_eq!(lower("tabs\n  tab value={(\"a\")} label=\"A\"").unwrap(), lower("tabs\n  tab value=\"a\" label=\"A\"").unwrap());
    assert!(lower("tabs\n  tab value={7} label=\"A\"").unwrap_err().to_string().contains("value"));
    for (source, header) in [
        (PAGES[6].0, "Albums"),
        ("tabs bind=page\n  tab value=\"a\"\n    \"Albums\"", "Albums"),
        ("tabs bind=page\n  page value=\"a\" label=\"Library\"\n    \"Albums\"", "Library"),
    ] {
        let caption = lower(source).unwrap();
        let frame = host.frame(caption.as_bytes(), PAGES[6].1.as_bytes(), 320., 144., 1.).unwrap();
        let tab = frame.screen.nodes.iter().find(|node| node.key == "a").unwrap();
        assert_eq!(tab.name, header);
        assert!(frame.screen.nodes.iter().any(|node| node.text == "Albums"));
    }
    let implicit = lower("tabs bind=page\n  tab label={caption}").unwrap();
    let frame = host.frame(implicit.as_bytes(), br#"{"caption":"Photo Albums"}"#, 320., 144., 1.).unwrap();
    assert_eq!(inuit::tap_line(&frame, 40., 16., serde_json::Value::Null)["key"], "photo_albums");
    for (index, expected) in ["Photos screen", "Files screen", "Photos screen"].iter().enumerate() {
        let frame = host.frame(ir.as_bytes(), PAGES[index].1.as_bytes(), 320., 144., 1.).unwrap();
        let panels: Vec<_> = frame.screen.nodes.iter().map(|n| n.text).filter(|t| t.ends_with(" screen")).collect();
        assert_eq!(panels, [*expected]);
        let tap = inuit::tap_line(&frame, 240., 16., serde_json::Value::Null);
        assert_eq!(tap["event"], "page");
        assert_eq!(tap["key"], "files");
    }
    let ir = inuit_crepus::lower_for_inuit(PAGES[5].0).unwrap();
    let frame = host.frame(ir.as_bytes(), PAGES[5].1.as_bytes(), 320., 144., 1.).unwrap();
    let tab = frame.screen.nodes.iter().find(|node| node.key == "files").unwrap();
    assert_eq!(tab.name, "Files");
    assert_eq!(tab.semantics.unwrap().icon, "folder");
    assert_eq!(inuit::tap_line(&frame, 40., 16., serde_json::Value::Null)["key"], "files");
    for (template, context) in [PAGES[4], (PAGES[5].0, r#"{"locked":true,"tab_value":"files","tab_label":"Files"}"#)] {
        let ir = inuit_crepus::lower_for_inuit(template).unwrap();
        let frame = host.frame(ir.as_bytes(), context.as_bytes(), 320., 144., 1.).unwrap();
        assert_eq!(inuit::tap_line(&frame, 40., 16., serde_json::Value::Null)["hit"], false);
    }
    assert!(inuit_crepus::lower_for_inuit("tabs bogus=1").unwrap_err().to_string().contains("bogus"));
    let bad = br#"{"version":7,"root":[{"kind":"tabs","tabs":7}]}"#;
    let error = host.frame(bad, b"{}", 320., 64., 1.).err().unwrap();
    assert!(error.to_string().contains("tabs array"));
    control_cases(PAGES);
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn tabs_match_the_host() {
    let (input, pixels) = control_cases(PAGES);
    assert!(guest(FACE, &input, &["--controls"]) == pixels, "tab pixels differ");
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn mesh_pixels_and_taps_follow_the_nearest_face() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut input = include_bytes!("../../../examples/effects/mesh.v7.json").to_vec();
    input.push(0);
    // Both faces cover the first eight samples. The crossing changes rows with x.
    let taps = [
        (60, 70, "port"), (100, 70, "starboard"), (79, 70, "port"), (80, 69, "starboard"),
        (84, 62, "port"), (84, 63, "starboard"), (75, 76, "port"), (75, 77, "starboard"),
        (16, 22, ""), (25, 23, "port"), (143, 117, ""), (18, 70, ""),
        (8, 22, ""), (122, 29, "port"), (37, 110, "starboard"), (0, 0, ""),
    ];
    for (x, y, _) in taps { input.extend([x, y]); }
    let output = guest(font, &input, &["--mesh"]);
    let (direct, rest) = output.split_at(160 * 140 * 4);
    let (replay, rest) = rest.split_at(direct.len());

    // At focal length 48 the port triangle projects to (8,22), (152,22),
    // (80,130); starboard reflects it about y=70. Use twice the pixel-centre
    // displacement from (80,70) so all edge tests are integer comparisons.
    for y in 0i32..140 {
        for x in 0i32..160 {
            let (u, v) = (2 * x + 1 - 160, 2 * y + 1 - 140);
            let inside = (u.abs() - 96).max(0).pow(2) + (v.abs() - 64).max(0).pow(2) <= 32 * 32;
            let port = inside && 3 * u.abs() + 2 * v <= 240;
            let starboard = inside && 3 * u.abs() - 2 * v <= 240;
            // In the overlap, subtracting the two interpolated reciprocal
            // depths gives -(3u + 2v) / 1728. The larger reciprocal wins.
            let bgra = if port && (!starboard || 3 * u + 2 * v <= 0) {
                [71, 82, 236, 255]
            } else if starboard {
                [176, 232, 255, 255]
            } else {
                [56, 44, 22, 255]
            };
            let at = (y * 160 + x) as usize * 4;
            assert_eq!(direct[at..at + 4], bgra, "render at ({x},{y})");
            assert_eq!(replay[at..at + 4], bgra, "paint at ({x},{y})");
        }
    }
    let mut actions = std::str::from_utf8(&rest[4..]).unwrap().split_terminator('\0');
    for (x, y, expected) in taps {
        assert_eq!(actions.next(), Some(expected), "tap at ({x}.5,{y}.5)");
    }
    assert_eq!(actions.next(), None);
    assert_eq!(u32::from_le_bytes(rest[..4].try_into().unwrap()), 6);
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn missing_score_selects_the_same_pixels_as_the_host() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let ir = br##"{"version":7,"root":[{"kind":"if","condition":"score < -1",
        "thenChildren":[{"kind":"stack","axis":"row","style":{"width":96,"height":32,"backgroundColor":"#ff0000"}}],
        "elseChildren":[{"kind":"stack","axis":"row","style":{"width":96,"height":32,"backgroundColor":"#0000ff"}}]}]}"##;
    let mut input = Vec::new();
    let mut expected = Vec::new();
    for (data, bgra) in [("{}", [0, 0, 255, 255]), (r#"{"score":-1}"#, [255, 0, 0, 255])] {
        let frame = host.frame(ir, data.as_bytes(), 96., 32., 1.).unwrap();
        let pixels = inuit::software(&frame);
        assert!(pixels.chunks_exact(4).all(|pixel| pixel == bgra));
        expected.extend(pixels);
        input.extend_from_slice(ir);
        input.push(0);
        input.extend_from_slice(data.as_bytes());
        input.push(0);
    }
    assert!(guest(font, &input, &[]) == expected, "score branch pixels differ");
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn dashed_masks_match_host_pixels() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let mut input = Vec::new();
    let mut expected = Vec::new();
    for (radius, angle, color) in [(0, 0, "#000000"), (8, 0, "#000000"), (16, 0, "#000000"), (6, 12, "#00000080")] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"stack","axis":"column","style":{
            "width":96,"height":32,"borderColor":color,"backgroundColor":"#ffffff","rotate":angle,
            "cornerRadius":radius,"borderWidth":1.5,"classes":["border-dashed"]
        }}]}).to_string();
        let frame = host.frame(ir.as_bytes(), b"{}", 96., 32., 1.).unwrap();
        let pixels = inuit::software(&frame);
        if angle == 0 {
            let edge = &pixels[16 * 4..80 * 4];
            assert!(edge.chunks_exact(4).any(|p| p[0] == 0));
            assert!(edge.chunks_exact(4).any(|p| p[0] == 255));
        } else {
            assert!(pixels.chunks_exact(4).any(|p| p[0] == 127));
        }
        input.extend_from_slice(ir.as_bytes());
        input.extend_from_slice(b"\0{}\0");
        expected.extend(pixels);
    }
    assert!(guest(font, &input, &[]) == expected, "dashed border pixels differ");
}

#[test]
#[ignore = "requires the freestanding release library, QEMU and a Hebrew font"]
fn single_line_selection_matches_the_shaped_host() {
    let font = env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let font = fs::read(&font).expect("set INUIT_RTL_FONT to a font with Alef and A");
    let mut host = inuit::Host::new(font.clone(), 0).unwrap();
    let mut input = Vec::new();
    let mut frames = Vec::new();
    // No padding: the rightmost caret must scroll a pixel even when the glyph fits.
    for width in [96, 10] {
        let ir = serde_json::json!({"version":7,"root":[{"kind":"input","bind":"q","style":{
            "width":width,"height":32,"padding":0,"fontSize":24,"lineHeight":28,
            "foregroundColor":"#000000","backgroundColor":"#ffffff","cornerRadius":0
        }}]}).to_string();
        for text in ["א", "A", "\u{200f}M", "\u{200e}M"] {
            let end = text.len();
            for (caret, anchor) in [(0, 0), (end, end), (0, end), (end, 0)] {
                let data = serde_json::json!({"q":text,"inuit":{"fields":{"#0":{"caret":caret,"anchor":anchor}}}}).to_string();
                let frame = host.frame(ir.as_bytes(), data.as_bytes(), 96., 32., 1.).unwrap();
                let node = frame.layout.nodes[1];
                assert!(node.text.unwrap().glyphs.iter().any(|g| g.glyph != 0), "missing {text}");
                let bar = inuit::caret_rect(&frame).unwrap();
                for json in [&ir, &data] {
                    input.extend_from_slice(json.as_bytes());
                    input.push(0);
                }
                frames.push((width, text, caret, anchor, bar, inuit::software(&frame)));
            }
        }
    }
    let output = guest(&font, &input, &[]);
    const BYTES: usize = 96 * 32 * 4;
    assert_eq!(output.len(), frames.len() * BYTES);
    let mut failures = 0;
    for ((width, text, caret, anchor, (x, y, w, h), expected), actual) in frames.into_iter().zip(output.chunks_exact(BYTES)) {
        // A clipped or missing caret cannot pass just because the host also lost it.
        let bar = |pixels: &[u8]| (0..width).find(|&col| (y as usize..(y + h) as usize).all(|row| {
            let at = (row * 96 + col) * 4;
            pixels[at..at + 4] == [0, 0, 0, 255]
        }));
        assert!(w == 1. && h > 0. && x >= 0. && x + w <= width as f32);
        assert_eq!(bar(&expected), Some(x as usize));
        let different = expected.chunks_exact(4).zip(actual.chunks_exact(4)).filter(|(a, b)| a != b).count();
        let guest = bar(actual);
        println!("{text} width={width} caret={caret} anchor={anchor} host={x} guest={guest:?} height={h} different={different}");
        if different != 0 || guest != Some(x as usize) { failures += 1; }
    }
    assert_eq!(failures, 0, "QEMU frames that differ from the shaped host");
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn inherited_link_axes_fit_the_64_kib_guest_stack() {
    use serde_json::json;
    let node = json!({"kind":"text","style":{"id":"route","fontSize":16,"lineHeight":22,
        "letterSpacing":-2,"fontWeight":700,"fontWidth":75,"foregroundColor":"#0000ff"},"parts":[
        {"kind":"literal","value":"x\u{301}\u{302}A","link":"0","onClick":"/open0"},
        {"kind":"literal","value":"W\u{302}\u{301}B","link":"1","onClick":"/open1"}
    ]});
    // One more parent exceeds the JSON depth limit for inline parts.
    guarded_render(node, 128);
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn mixed_field_ligatures_fit_the_64_kib_guest_stack() {
    guarded_render(serde_json::json!({"kind":"stack","axis":"column","style":{
        "width":32,"height":32,"overflowHidden":true,"classes":["grid","grid-cols-[auto]","grid-rows-1"],
        "fontSize":11,"lineHeight":12,"letterSpacing":-1,"fontWeight":600,"fontWidth":83
    },"children":[{"kind":"input","bind":"s"}]}), 32);
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn deep_flex_stacks_fit_the_64_kib_guest_stack() {
    use serde_json::json;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    for axis in ["row", "column"] {
        let mut node = json!({"kind":"text","content":"x"});
        for _ in 0..22 {
            node = json!({"kind":"stack","axis":axis,"style":{
                "flexGrow":1,"flexShrink":1,"flexBasis":"0%"
            },"children":[node]});
        }
        assert!(stack_guest(font, node, json!({}), 160, 96));
    }
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn wrapped_rows_match_host_pixels_and_fit_the_64_kib_guest_stack() {
    use serde_json::json;
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let children = vec![json!({"kind":"stack","axis":"column","style":{
        "width":10.125,"height":6.25,"marginLeft":0.5,"marginBottom":0.25,"backgroundColor":"#ff0000"
    }}); 17];
    let ir = json!({"version":7,"root":[{"kind":"stack","axis":"row","spacing":0.25,
        "style":{"flexWrap":true},"children":children}]}).to_string();
    let frame = host.frame(ir.as_bytes(), b"{}", 96., 32., 1.).unwrap();
    assert_eq!(frame.layout.nodes.last().unwrap().rect.y, 13.5);
    let pixels = inuit::software(&frame);
    let last = (16 * 96 + 5) * 4;
    assert_eq!(&pixels[last..last + 3], &[0, 0, 255]);
    assert!(guest(font, &[ir.as_bytes(), b"\0{}\0"].concat(), &[]) == pixels, "wrapped pixels differ");

    let mut node = json!({"kind":"text","content":"x"});
    for _ in 0..22 {
        node = json!({"kind":"stack","axis":"row","style":{"flexWrap":true,"padding":1},"children":[node]});
    }
    assert!(stack_guest(font, node, json!({}), 160, 96));
}

#[test]
#[ignore = "requires the freestanding release library and QEMU"]
fn clamped_hebrew_without_ellipsis_fits_the_64_kib_guest_stack() {
    use serde_json::json;
    let font = subset::ascii(include_bytes!("../../../examples/fonts/GeistMono[wght].ttf"));

    let mut node = json!({"kind":"input","bind":"s","multiline":true,"style":{"lineClamp":1}});
    for level in 0..21 {
        let mut style = if level == 0 {
            json!({"width":35,"height":72,"overflowHidden":true,"fontSize":20,"lineHeight":24,
                "fontWeight":600,"fontWidth":83,"letterSpacing":-3})
        } else { json!({"width":35,"height":72,"overflowHidden":true}) };
        if level % 2 == 0 || level == 1 { style["classes"] = json!(["grid","grid-cols-[auto]","grid-rows-1"]); }
        node = json!({"kind":"stack","axis":"column","style":style,"children":[node]});
    }
    let data = json!({"s":"שיווך","inuit":{"fields":{"#0":{"caret":10,"anchor":2}}}});
    // The restricted face has no Hebrew ink. Require measurement, not rasterization.
    stack_guest(&font, node, data, 300, 100);
}

fn guarded_render(mut node: serde_json::Value, width: usize) {
    use serde_json::json;
    for level in 0..21 {
        let mut style = json!({"width":width,"height":32,"overflowHidden":true});
        if level % 2 == 0 { style["classes"] = json!(["grid","grid-cols-[auto]","grid-rows-1"]); }
        node = json!({"kind":"stack","axis":"column","style":style,"children":[node]});
    }
    let font = include_bytes!("../../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    let data = json!({"s":"אב ffi ffl גד","inuit":{"fields":{"#0":{"caret":17,"anchor":0}}}});
    assert!(stack_guest(font, node, data, 128, 32), "no glyphs rasterized");
}

fn stack_guest(font: &[u8], node: serde_json::Value, data: serde_json::Value, width: u16, height: u16) -> bool {
    let mut input = width.to_le_bytes().to_vec();
    input.extend(height.to_le_bytes());
    serde_json::to_writer(&mut input, &serde_json::json!({"version":7,"root":[node]})).unwrap();
    input.push(0);
    serde_json::to_writer(&mut input, &data).unwrap();
    guest(font, &input, &["--stack"]) == [1]
}

fn guest(font: &[u8], input: &[u8], args: &[&str]) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut child = Command::new("python3").current_dir(root)
        .arg("crates/inuit-abi/tests/guest/qemu/graphemes.py")
        .arg(env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into())).arg(font.len().to_string())
        .args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut stdin = child.stdin.take().unwrap();
    stdin.write_all(font).unwrap();
    stdin.write_all(input).unwrap();
    drop(stdin);
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    output.stdout
}
