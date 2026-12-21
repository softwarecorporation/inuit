fn main() {
    let source = include_str!("../../examples/companion/CompanionScreen.inui");
    let ir = inuit_crepus::lower_for_inuit(source).unwrap();
    let mut host = inuit::Host::new(
        include_bytes!("../../examples/fonts/Geist-Regular.ttf").to_vec(),
        0,
    )
    .unwrap();
    host.set_folder("../../examples/companion");
    let frame = host
        .frame(
            ir.as_bytes(),
            include_bytes!("../../examples/companion/context.json"),
            390.,
            844.,
            2.,
        )
        .unwrap();
    let rects: Vec<_> = frame
        .records
        .iter()
        .filter(|r| r.op == inuit_scene::op::RECT)
        .collect();
    assert_eq!(rects.len(), 6);
    println!("{rects:#?}");
}
