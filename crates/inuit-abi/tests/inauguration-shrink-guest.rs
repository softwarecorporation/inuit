//! Compare the freestanding x86_64 object of `inaug/layout/shrink.in` with the
//! shrinking of the children of a stack in the Rust, over the cases that the Mac
//! test reads too.
//!
//! `inaug/layout/shrink.in` divides the shortage in numbers of 64 bits, which the
//! compiler computes for the guest in software. The harness calls
//! `inuit-layout-shrink` with the same children and the same shortage as the
//! Rust and demands that every size and factor afterwards and the shortage
//! that is left are the same, a NaN being the same as any NaN. One case in
//! forty of those drawn from the seed is read, and every other case. Without
//! the compiler `in`, without `clang` or without an x86_64 runtime the test
//! prints one line and passes.
//! The same guest build also compares capped growth using `common/grow.rs`.

/// The cases of the Mac test `inauguration-shrink.rs` in `inuit-layout`. A
/// guest test reads the same cases, so the two cannot drift apart.
#[path = "../../inuit-layout/tests/common/shrink.rs"]
mod shrink;

#[path = "../../inuit-layout/tests/common/grow.rs"]
mod grow;

#[path = "common/guest.rs"]
mod guest;

/// How many cases drawn from the seed are written: one in forty.
const EVERY: usize = 40;

/// The cases of kind 24 for the harness: every call, with what the Rust gives.
fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(24u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    shrink::for_each(EVERY, |case| {
        let (expected, left) = shrink::answer(&case);
        bytes.extend((case.children.len() as u64).to_le_bytes());
        bytes.extend(u64::from(case.deficit.to_bits()).to_le_bytes());
        for child in &case.children {
            for bits in [child.main.to_bits(), child.least.to_bits(), child.factor.to_bits()] {
                bytes.extend(u64::from(bits).to_le_bytes());
            }
        }
        bytes.extend(u64::from(left.to_bits()).to_le_bytes());
        for child in &expected {
            for bits in [child.main.to_bits(), child.least.to_bits(), child.factor.to_bits()] {
                bytes.extend(u64::from(bits).to_le_bytes());
            }
        }
        count += 1;
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

/// Kind 35 has the shrink record format, with maxima and unused room instead.
fn grow_cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(35u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let count = grow::for_each(|case| {
        let (expected, left) = grow::answer(&case);
        bytes.extend((case.children.len() as u64).to_le_bytes());
        bytes.extend(u64::from(case.left.to_bits()).to_le_bytes());
        for child in &case.children {
            for value in child {
                bytes.extend(u64::from(value.to_bits()).to_le_bytes());
            }
        }
        bytes.extend(u64::from(left.to_bits()).to_le_bytes());
        for child in &expected {
            for value in child {
                bytes.extend(u64::from(value.to_bits()).to_le_bytes());
            }
        }
    });
    bytes[12..16].copy_from_slice(&(count as u32).to_le_bytes());
    bytes
}

#[test]
fn guest_shrinking_and_growing_children_match_rust() {
    guest::compare("shrink", std::iter::once_with(cases).chain(std::iter::once_with(grow_cases)));
}
