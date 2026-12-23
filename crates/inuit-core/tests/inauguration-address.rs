//! Compares the addresses of the items of a list as Rust writes them and as
//! Inauguration does.
//!
//! `inaug/data/address.in` holds `decimal`, `concat`, `item_address` and `unnamed` of
//! `inuit_core::lower` written in Inauguration. When the build of `inuit-inaug`
//! has compiled its library, it is linked here and each function is called
//! through C in the same arena as the Rust function, over the cases of
//! `common/addresses.rs`: every number up to 20,000 and the edges of the word,
//! every list of up to three pieces of text, every name of a list of up to
//! three pieces with positions at the edges, and names in and out of loops.
//! Each is asked with one byte too little room for its text, with exactly
//! enough and with two bytes to spare. The code, the place and the length of
//! the text or the size needed, the bytes handed out and every byte of the
//! arena must be the same. Without the library the test prints one line and
//! passes.

#[path = "common/addresses.rs"]
mod addresses;

use addresses::{Call, FILL};

#[test]
fn oversized_joins_preserve_the_arena_and_saturate_the_required_size() {
    let Some(inaug) = inuit_inaug::address() else { return };
    let max = isize::MAX as usize;
    for (lengths, expected) in [
        ([max, 1, 0], max + 4),
        ([max, max, 0], usize::MAX),
        ([max, max, 8], usize::MAX),
    ] {
        let mut block = [FILL; 16];
        let base = block.as_mut_ptr() as usize;
        let mut arena = [base, base + block.len(), base + 3];
        let mut out = [1, 0];
        let pairs = [0, lengths[0], 0, lengths[1], 0, lengths[2]];
        // SAFETY: the three descriptors are readable. No join fits the
        // remaining 13 bytes, so the call must not read any source bytes.
        let code = unsafe { (inaug.concat)(arena.as_mut_ptr(), pairs.as_ptr(), 3, out.as_mut_ptr()) };
        assert_eq!((code, out), (3, [0, expected]));
        assert_eq!(arena, [base, base + block.len(), base + 3]);
        assert_eq!(block, [FILL; 16]);
    }
}

fn bytes(words: &mut [u64]) -> &mut [u8] {
    // SAFETY: a word is bytes and every byte count is allowed here.
    unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), words.len() * 8) }
}

#[test]
fn addresses_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::address() else {
        println!("inauguration: the library of inaug/data/address.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    let Some(scratch) = inuit_inaug::arena() else {
        panic!("the arena of inaug/data/scratch.in is not linked into this test. The build of inuit-inaug links it with the library that holds it.");
    };

    let pattern = u64::from(FILL) * 0x0101_0101_0101_0101;
    let mut block = vec![pattern; addresses::MOST_ROOM / 8];
    let mut arena = [0usize; 3];
    let mut out = [usize::MAX; 2];
    let mut needed = 0;

    let cases = addresses::for_each(|case| {
        let context = case.describe();
        let room = case.room;
        bytes(&mut block)[..room].fill(FILL);
        // SAFETY: the block, the three words of the arena, `out` and `needed`
        // are separate from one another and live for every call.
        unsafe {
            assert_eq!((scratch.start)(arena.as_mut_ptr(), block.as_mut_ptr().cast(), room), 0);
            if case.before > 0 {
                let taken = (scratch.alloc)(arena.as_mut_ptr(), case.before, 1, &mut needed);
                assert!(!taken.is_null(), "the block before the call fits: {context}");
            }
            out = [usize::MAX; 2];
            let status = match &case.call {
                Call::Decimal(value) => (inaug.decimal)(arena.as_mut_ptr(), *value, out.as_mut_ptr()),
                Call::Concat(parts) => {
                    let pairs: Vec<usize> = parts.iter().flat_map(|part| [part.as_ptr() as usize, part.len()]).collect();
                    (inaug.concat)(arena.as_mut_ptr(), pairs.as_ptr(), parts.len(), out.as_mut_ptr())
                }
                Call::Item { list, position } => {
                    (inaug.item)(arena.as_mut_ptr(), list.as_ptr(), list.len(), *position, out.as_mut_ptr())
                }
                Call::Unnamed { index, turn } => {
                    let (list, len, position, alone) = match turn {
                        Some((list, position, alone)) => (list.as_ptr(), list.len(), *position, usize::from(*alone)),
                        None => (std::ptr::null(), 0, 0, 0),
                    };
                    (inaug.unnamed)(
                        arena.as_mut_ptr(),
                        *index as usize,
                        usize::from(turn.is_some()),
                        list,
                        len,
                        position,
                        alone,
                        out.as_mut_ptr(),
                    )
                }
            };
            assert_eq!(status as u64, case.status, "the code: {context}");
            let place = if case.status == 0 { block.as_ptr() as usize + case.place as usize } else { 0 };
            assert_eq!(out[0], place, "where the text lies: {context}");
            assert_eq!(out[1] as u64, case.length, "the length or the size needed: {context}");
            assert_eq!((scratch.used)(arena.as_ptr()), case.used, "the bytes handed out: {context}");
            assert_eq!(&bytes(&mut block)[..room], &case.arena[..], "the arena after the call: {context}");
        }
    });
    println!("{cases} cases of the addresses of the items of a list compared: the code, where the text lies, its length or the size needed, the bytes handed out and every byte of the arena.");
}
