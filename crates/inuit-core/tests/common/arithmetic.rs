/// Rust leaves the sign and payload of arithmetic NaNs unspecified. Check the
/// whole ABI word first so a stray high bit cannot masquerade as a float.
pub fn same_f32(a: u64, b: u64) -> bool {
    let nan = |word| u32::try_from(word).is_ok_and(|bits| f32::from_bits(bits).is_nan());
    a == b || (nan(a) && nan(b))
}
