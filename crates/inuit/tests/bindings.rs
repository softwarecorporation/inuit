use inuit::Host;

const MONO: &[u8] = include_bytes!("../../../examples/fonts/GeistMono[wght].ttf");

#[test]
fn frame_reports_the_input_binding_with_an_invalid_index() {
    let mut host = Host::new(MONO.to_vec(), 0).unwrap();
    let ir = br#"{"version":7,"root":[{"kind":"input","bind":"query[bad]"}]}"#;
    let context = br#"{"query":"files"}"#;
    let error = host.frame(ir, context, 100., 100., 1.).err().expect("invalid input binding was accepted");
    assert!(error.to_string().contains("query[bad]"), "{error}");
}
