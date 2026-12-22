//! Compares the list that grows in an arena as Rust keeps it and as Inauguration
//! does.
//!
//! `inaug/list.in` holds `ScratchVec` of `inuit_core::scratch` written in
//! Inauguration. When the build of `inuit-inaug` has compiled its library, it
//! is linked here and a list is opened and pushed into through C,
//! step by step beside the Rust list, over the cases of `common/lists.rs`:
//! items of twelve kinds, lists opened with room for no item to eight, up to
//! seventeen items pushed, arenas with one byte too little for each block the
//! list takes, with exactly enough and with room to spare, bytes handed out
//! before the list is opened, and the largest capacities a word can hold. After
//! every step the code, the size needed, the block of the list, its room, its
//! number of items, the bytes handed out and every byte of the arena must be
//! the same. Without the library the test prints one line and passes.

#[path = "common/lists.rs"]
mod lists;

// The block the arena is cut from holds the largest arena of the cases.
const _: () = assert!(std::mem::size_of::<lists::Block>() == lists::MOST_ROOM);

use lists::{Step, UNWRITTEN};
use std::path::Path;

#[test]
fn lists_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::list() else {
        println!("inauguration: the library of inaug/list.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    let Some(scratch) = inuit_inaug::arena() else {
        panic!("the arena of inaug/scratch.in is not linked into this test. The build of inuit-inaug links it with the library that holds it.");
    };
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../inaug/list.in");
    let declared = std::fs::read_to_string(&source).unwrap().lines().filter(|line| line.starts_with("fn ")).count();
    assert_eq!(inaug.kept(), declared, "the binding must name every function in inaug/list.in");

    let mut block = lists::Block::filled();
    let mut arena = [0usize; 3];
    let mut list = [UNWRITTEN as usize; 5];
    let mut needed = 0;

    let cases = lists::for_each(|case| {
        let context = case.describe();
        let plan = case.plan;
        let room = plan.room;
        // SAFETY: the block, the words of the arena and of the list and `needed`
        // are separate from one another and live for every call.
        unsafe {
            match &case.step {
                Step::Open { count } => {
                    // A list that is opened starts a new arena.
                    block.bytes()[..room].fill(lists::FILL);
                    assert_eq!((scratch.start)(arena.as_mut_ptr(), block.bytes().as_mut_ptr().cast(), room), 0);
                    if plan.before > 0 {
                        let taken = (scratch.alloc)(arena.as_mut_ptr(), plan.before, 1, &mut needed);
                        assert!(!taken.is_null(), "the block before the list fits: {context}");
                    }
                    list.fill(UNWRITTEN as usize);
                    needed = 0;
                    let status = (inaug.open)(
                        arena.as_mut_ptr(),
                        list.as_mut_ptr(),
                        *count,
                        plan.kind.size,
                        plan.kind.align,
                        &mut needed,
                    );
                    assert_eq!(status as u64, case.status, "the code: {context}");
                    if case.status == 3 {
                        assert_eq!(needed as u64, case.needed, "the size needed: {context}");
                        let untouched = [UNWRITTEN as usize; 5];
                        assert_eq!(list, untouched, "nothing is written to a list that is not opened: {context}");
                    }
                }
                Step::Push { value } => {
                    assert_eq!(value.len(), plan.kind.size);
                    needed = 0;
                    let status = (inaug.push)(arena.as_mut_ptr(), list.as_mut_ptr(), value.as_ptr(), &mut needed);
                    assert_eq!(status as u64, case.status, "the code: {context}");
                    if case.status == 3 {
                        assert_eq!(needed as u64, case.needed, "the size needed: {context}");
                    }
                }
            }
            if case.status == 0 {
                // The block is named by its offset from the first byte of the
                // arena, except for an item of no bytes, which has no block.
                let base = block.address();
                let mut written: [u64; 5] = list.map(|word| word as u64);
                if plan.kind.size > 0 {
                    written[0] = (list[0] - base) as u64;
                } else {
                    written[0] = 0;
                }
                assert_eq!(written, case.words, "the words of the list: {context}");
            }
            assert_eq!((scratch.used)(arena.as_ptr()), case.used, "the bytes handed out: {context}");
            assert_eq!(&block.bytes()[..room], &case.arena[..], "the arena after the step: {context}");
        }
    });
    println!("{cases} steps of the list that grows in an arena compared: the code, the size needed, the block, the room, the items, the bytes handed out and every byte of the arena.");
}
