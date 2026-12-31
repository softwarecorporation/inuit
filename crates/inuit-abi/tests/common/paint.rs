//! The paint and edge guests take the same ten input words and Rust answer.

#[path = "../../../inuit-soft/tests/common/paint.rs"]
mod paint;

pub fn cases(kind: u32) -> Vec<u8> {
    let mut bytes = super::guest::header(kind, 0);
    let mut count = 0u32;
    // Sample one in ten seeded cases, as in both original guest comparisons.
    paint::for_each(10, |ask| {
        if !paint::same_on_every_machine(ask) {
            return;
        }
        let function = match ask {
            paint::Ask::Distance(..) => 0u64,
            paint::Ask::Coverage(_) => 1,
        };
        bytes.extend(function.to_le_bytes());
        let mut words = paint::numbers(ask);
        words.resize(10, 0);
        for word in words {
            bytes.extend(u64::from(word).to_le_bytes());
        }
        bytes.extend(paint::answer(ask).to_le_bytes());
        count += 1;
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}
