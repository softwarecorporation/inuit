/// The cases of the Mac test `inauguration-style.rs` in `inuit-core`. A guest
/// test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-core/tests/common/style_names.rs"]
mod style_names;

#[path = "common/guest.rs"]
mod guest;

/// How many cases are written: one in ten.
const EVERY: usize = 10;

/// The cases of kind 17 for the harness, with what the Rust gives for each.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(17u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = style_names::for_each(EVERY, |case| {
        let expected = style_names::answer(case);
        bytes.extend(u64::from(case.function).to_le_bytes());
        bytes.extend((case.class.len() as u64).to_le_bytes());
        // The class in a block whose size is a multiple of eight bytes.
        bytes.extend(case.class.as_bytes());
        let padding = (8 - case.class.len() % 8) % 8;
        bytes.resize(bytes.len() + padding, 0);
        bytes.extend(u64::from(expected.code).to_le_bytes());
        bytes.extend(expected.first.to_le_bytes());
        bytes.extend(expected.second.to_le_bytes());
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_class_names_match_rust() {
    guest::compare("style", std::iter::once_with(cases));
}
