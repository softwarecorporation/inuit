#[path = "common/guest.rs"]
mod guest;
#[path = "../../inuit-scene/tests/common/viewport.rs"]
mod viewport;

#[test]
fn guest_viewport_matches_rust() {
    guest::compare(
        "viewport",
        std::iter::once_with(|| {
            let mut bytes = b"INUITCG1".to_vec();
            bytes.extend(26u32.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            let mut count = 0u32;
            for case in viewport::cases() {
                for n in case.rect.into_iter().chain(case.view).chain(case.effects) {
                    bytes.extend(u64::from(n.to_bits()).to_le_bytes());
                }
                for word in case.expected() {
                    bytes.extend(word.to_le_bytes());
                }
                count += 1;
            }
            bytes[12..16].copy_from_slice(&count.to_le_bytes());
            bytes
        }),
    );
}
