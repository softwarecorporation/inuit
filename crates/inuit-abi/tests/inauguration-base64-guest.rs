#[path = "common/guest.rs"]
mod guest;

#[test]
fn embedded_picture_groups_and_separators() {
    let alphabet = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut file = b"INUITCG1".to_vec();
    file.extend(46u32.to_le_bytes());
    file.extend(1024u32.to_le_bytes());
    for byte in 0..=255u8 {
        for tail in 0..4 {
            let mut text = alphabet.repeat(3);
            text.insert(byte as usize % 64, byte);
            text.truncate(192 - tail);
            let bits: Vec<_> = text.iter().filter_map(|c| alphabet.iter().position(|a| a == c))
                .flat_map(|v| (0..6).rev().map(move |shift| (v >> shift) as u8 & 1)).collect();
            let expected: Vec<_> = bits.chunks_exact(8)
                .map(|chunk| chunk.iter().fold(0u8, |n, bit| (n << 1) | bit)).collect();
            let mut out = [0xa5; 145];
            if let Some(n) = inuit_inaug::decode_base64(&text, &mut out[1..]) {
                assert_eq!(&out[1..][..n], expected);
                assert_eq!(out[0], 0xa5);
            } else {
                assert_ne!(option_env!("INUIT_INAUGURATION"), Some("required"));
            }
            file.extend((text.len() as u32).to_le_bytes());
            file.extend((expected.len() as u32).to_le_bytes());
            file.extend(text);
            file.extend(expected);
        }
    }
    guest::compare("base64", [file].into_iter());
}
