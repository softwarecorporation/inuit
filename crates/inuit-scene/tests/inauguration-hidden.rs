//! Compares the removal of the draws that a later solid rectangle hides, as the
//! Rust does it and as Inauguration does it.
//!
//! `inaug/scene/hidden.in` holds `compact` of `inuit_scene` written in Inauguration.
//! That file needs a compiler that has the type `f32`; the release `0.9.322`
//! of Inauguration builds nothing of `inaug/`. When a compiler with the type has built its library for
//! this machine, the library is linked here and is called through C on the
//! same records as the Rust function, over the cases of `common/hidden.rs`:
//! lists of up to forty records whose rectangles lie on a grid, where one often
//! hides another, and lists with the numbers at the edges of what a solid
//! rectangle may have. How many records are left, every byte of every record
//! and every start must be the same. Without the library the test prints one
//! line and passes.
//!
//! This runs on this Mac alone. The object the compiler writes for the guest
//! uses vector registers, which Space's guest has none of.

#[path = "common/hidden.rs"]
mod hidden;

use inuit_scene::DrawRecord;

/// What differs between what the port gives and what the Rust gives, or `None`
/// when nothing does.
fn difference(left: usize, records: &[DrawRecord], starts: &[usize], expected: &hidden::Kept) -> Option<String> {
    if left != expected.count {
        return Some(format!("the records left: {left} and {}", expected.count));
    }
    if let Some(different) = first_different(records, &expected.records) {
        return Some(different);
    }
    for (at, (port, rust)) in starts.iter().zip(&expected.starts).enumerate() {
        if port != rust {
            return Some(format!("start {at}: {port} and {rust}"));
        }
    }
    None
}

/// The sixteen words of 32 bits of a record.
fn words(record: &DrawRecord) -> [u32; 16] {
    // SAFETY: every field of a record is a number of 32 bits and nothing else.
    unsafe { *(record as *const DrawRecord).cast::<[u32; 16]>() }
}

/// Where two lists of records differ, word by word, or `None` when they do not.
/// A record that holds a NaN never equals another in the Rust, even the same
/// words, so the words are compared.
fn first_different(left: &[DrawRecord], right: &[DrawRecord]) -> Option<String> {
    for (at, (left, right)) in left.iter().zip(right).enumerate() {
        for (word, (left, right)) in words(left).into_iter().zip(words(right)).enumerate() {
            if left != right {
                return Some(format!("record {at}, word {word}: {left:#010x} and {right:#010x}"));
            }
        }
    }
    None
}

#[test]
fn hidden_draws_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::hidden() else {
        println!("inauguration: the library of inaug/scene/hidden.in is not linked into this test, so nothing was compared. It needs a compiler of the generation that has the type f32; the release 0.9.322 builds nothing of inaug/.");
        return;
    };
    let mut drawn = 0;
    let mut with_hidden = 0;
    let cases = hidden::for_each(1, |case| {
        let context = format!("{:?} {:?}", case.records, case.starts);
        let expected = hidden::answer(case);
        let mut port_records = case.records.clone();
        let mut port_starts = case.starts.clone();
        // SAFETY: the function is lent the records and the starts it is given.
        let left = unsafe {
            (inaug.compact)(
                port_records.as_mut_ptr().cast(),
                port_records.len(),
                port_starts.as_mut_ptr(),
                port_starts.len(),
            )
        };
        if let Some(difference) = difference(left, &port_records, &port_starts, &expected) {
            panic!("{difference}: {context}");
        }
        drawn += case.records.len();
        with_hidden += usize::from(first_different(&case.records, &expected.records).is_some());
    });
    println!(
        "{cases} lists of records and {drawn} records in them compared: how many records are left, every record and every start are the same as the Rust gives. In {with_hidden} lists a draw was hidden."
    );
}
