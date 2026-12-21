use inuit_text::Face;

const GEIST: &[u8] = include_bytes!("../../../examples/fonts/Geist[wght].ttf");

#[test]
fn the_first_matching_pair_wins_in_each_lookup() {
    let face = Face::new(GEIST, 0, 400).unwrap();
    // Geist's lookup 0 names Ro and ke both individually and by class.
    // For "c, lookup 1 matches with zero, then lookup 0 moves c by -10.
    for (left, right, units) in [('R', 'o', -12), ('k', 'e', -50), ('"', 'c', -10)] {
        let actual = face.kerning(face.glyph(left), face.glyph(right)) * 1000.0;
        assert!((actual - units as f32).abs() < 0.01, "{left}{right}: {actual}, expected {units}");
    }
}
