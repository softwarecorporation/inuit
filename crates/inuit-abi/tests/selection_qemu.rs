//! Build `cargo build --release -p inuit-abi --target x86_64-unknown-none` first.
//! Run `cargo test -p inuit-abi --test selection_qemu -- --ignored --nocapture`.
use std::{env, fs, io::Write, path::Path, process::{Command, Stdio}};

#[test]
#[ignore = "requires the freestanding release library, QEMU and a Hebrew font"]
fn single_line_selection_matches_the_shaped_host() {
    let font = env::var_os("INUIT_RTL_FONT").unwrap_or_else(|| "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf".into());
    let mut host = inuit::Host::new(fs::read(&font).expect("set INUIT_RTL_FONT to a font with Alef and A"), 0).unwrap();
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
    let output = guest(Path::new(&font), &input, &[]);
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

fn guarded_render(mut node: serde_json::Value, width: usize) {
    use serde_json::json;
    for level in 0..21 {
        let mut style = json!({"width":width,"height":32,"overflowHidden":true});
        if level % 2 == 0 { style["classes"] = json!(["grid","grid-cols-[auto]","grid-rows-1"]); }
        node = json!({"kind":"stack","axis":"column","style":style,"children":[node]});
    }
    let ir = json!({"version":7,"root":[node]}).to_string();
    let font = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/fonts/InstrumentSans[wdth,wght].ttf");
    guest(&font, ir.as_bytes(), &["--stack"]);
}

fn guest(font: &Path, input: &[u8], args: &[&str]) -> Vec<u8> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut child = Command::new("python3").current_dir(root)
        .arg("crates/inuit-abi/tests/guest/qemu/graphemes.py")
        .arg(env::var_os("CARGO_TARGET_DIR").unwrap_or_else(|| "target".into())).arg(fs::canonicalize(font).unwrap())
        .args(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    output.stdout
}
