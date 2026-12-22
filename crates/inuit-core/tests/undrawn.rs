use inuit_core::scratch::Scratch;
use inuit_core::{read_view_ir, Screen};

fn leak<T>(value: T) -> &'static mut T {
    Box::leak(Box::new(value))
}

fn leak_bytes(bytes: Vec<u8>) -> &'static mut [u8] {
    Box::leak(bytes.into_boxed_slice())
}

fn warnings(extra: &str) -> Vec<&'static str> {
    let ir = format!(
        r#"{{"version":7,"root":[{{"kind":"stack","axis":"row","style":{{"width":48.0,"height":32.0{extra}}}}}]}}"#
    );
    let scratch = leak(Scratch::new(leak_bytes(vec![0u8; 64 * 1024])));
    let screen: Screen<'static> =
        read_view_ir(leak_bytes(ir.into_bytes()), Some(&b"{}"[..]), 1.0, scratch).unwrap();
    screen.warnings.iter().map(|warning| warning.text).collect()
}

#[test]
fn only_the_undrawn_style_warns() {
    assert_eq!(
        warnings(r#", "flexShrink":0.5, "unknownStyle":0.5"#),
        ["style `unknownStyle` is not drawn yet and is ignored"]
    );
    assert!(warnings(r#", "opacity":0.5"#).is_empty());
}

#[test]
fn zero_flex_shrink_is_silent() {
    assert!(warnings(r#", "flexShrink":0.0"#).is_empty());
}

#[test]
fn omitted_flex_shrink_is_silent() {
    assert!(warnings("").is_empty());
}
