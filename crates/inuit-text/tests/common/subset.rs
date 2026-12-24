// Replace the cmap with one format-6 subtable. The glyphs, variation
// tables and metrics stay intact, but U+2026 no longer maps to a glyph.
pub fn ascii(original: &[u8]) -> Vec<u8> {
    let face = inuit_text::Face::new(original, 0, 400).unwrap();
    let mut font = original.to_vec();
    let cmap = original[12..].chunks_exact(16).find(|entry| &entry[..4] == b"cmap").unwrap();
    let offset = u32::from_be_bytes(cmap[8..12].try_into().unwrap()) as usize;
    let header = [0, 1, 3, 1, 0, 12, 6, 266, 0, 0, 128];
    let ids = (0..128u8).map(|c| face.glyph(c.into()));
    for (slot, word) in font[offset..].chunks_exact_mut(2).zip(header.into_iter().chain(ids)) {
        slot.copy_from_slice(&word.to_be_bytes());
    }
    let restricted = inuit_text::Face::new(&font, 0, 400).unwrap();
    assert_eq!(restricted.glyph('…'), 0);
    assert_ne!(restricted.glyph('.'), 0);
    font
}
