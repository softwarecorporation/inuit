//! Compares the hidden text of a field as Rust writes it and as Inauguration
//! does.
//!
//! `inaug/input/mask.in` holds `hidden_text` and `caret_in_hidden` of
//! `inuit_core::lower` written in Inauguration. When the build of `inuit-inaug`
//! has compiled its library, it is linked here and both functions are called
//! through C with the same texts as the Rust functions, over the cases
//! of `common/hidden.rs`. The hidden text must be the same in every byte and lie
//! in an arena that holds the same bytes, with the size it needed when the arena
//! is too small; a caret, an anchor and a range being composed must land on the
//! same bytes among the bullets, and a word that the Rust leaves alone must not
//! be written. Without the library the test prints one line and passes.

#[path = "common/hidden.rs"]
mod hidden;

use hidden::{Ask, FILL, UNWRITTEN};

#[test]
fn keyboard_units_round_split_surrogates_back_to_the_source() {
    use inuit_core::edit::scalar_offset;
    let text = "abcdé😀文efgh";
    for (units, byte) in [0, 1, 2, 3, 4, 6, 6, 10, 13, 14, 15, 16, 17].into_iter().enumerate() {
        assert_eq!(scalar_offset(text, units), byte);
    }
    assert_eq!(scalar_offset(text, usize::MAX), text.len());
    assert_eq!(scalar_offset("", 1), 0);
    for prefix in 60..=65 {
        let text = format!("{}😀文é", "a".repeat(prefix));
        for (extra, bytes) in [0, 0, 4, 7, 9, 9].into_iter().enumerate() {
            assert_eq!(scalar_offset(&text, prefix + extra), prefix + bytes);
        }
    }
}

#[test]
fn bullets_use_only_their_final_bytes() {
    use inuit_core::{lower::hidden_text, scratch::Scratch};
    let mut bytes = [FILL; 13];
    let mut scratch = Scratch::new(&mut bytes);
    scratch.alloc(1, 1).unwrap();
    assert_eq!(hidden_text("", &mut scratch).unwrap(), "");
    assert_eq!(hidden_text("a😀文", &mut scratch).unwrap(), "••••");
    assert_eq!(scratch.used(), 13);

    let mut short = [FILL; 12];
    let mut scratch = Scratch::new(&mut short);
    scratch.alloc(1, 1).unwrap();
    assert_eq!(hidden_text("a😀文", &mut scratch).unwrap_err().needed, 13);
    assert_eq!(scratch.used(), 1);
    assert_eq!(short, [FILL; 12]);
}

fn bytes(words: &mut [u64]) -> &mut [u8] {
    // SAFETY: a word is bytes and every byte count is allowed here.
    unsafe { std::slice::from_raw_parts_mut(words.as_mut_ptr().cast(), words.len() * 8) }
}

#[test]
fn hidden_text_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::mask() else {
        println!("inauguration: the library of inaug/input/mask.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    let Some(scratch) = inuit_inaug::arena() else {
        panic!("the arena of inaug/data/scratch.in is not linked into this test. The build of inuit-inaug links it with the library that holds it.");
    };

    let pattern = u64::from(FILL) * 0x0101_0101_0101_0101;
    let mut block = vec![pattern; hidden::MOST_ROOM / 8];
    let mut arena = [0usize; 3];
    let mut out = [UNWRITTEN as usize; 4];

    let cases = hidden::for_each(|case| {
        let context = case.describe();
        out.fill(UNWRITTEN as usize);
        // SAFETY: the block, the three words of the arena and the four words of
        // `out` are separate from one another and live for every call.
        unsafe {
            match &case.ask {
                Ask::Text(text) => {
                    let room = case.room;
                    bytes(&mut block)[..room].fill(FILL);
                    assert_eq!((scratch.start)(arena.as_mut_ptr(), block.as_mut_ptr().cast(), room), 0);
                    let status = (inaug.text)(arena.as_mut_ptr(), text.as_ptr(), text.len(), out.as_mut_ptr());
                    assert_eq!(status as u64, case.status, "the code: {context}");
                    let place = if case.status == 0 { block.as_ptr() as usize + case.place as usize } else { 0 };
                    assert_eq!(out[0], place, "where the text lies: {context}");
                    assert_eq!(out[1] as u64, case.length, "the length or the size needed: {context}");
                    assert_eq!((scratch.used)(arena.as_ptr()), case.used, "the bytes handed out: {context}");
                    assert_eq!(&bytes(&mut block)[..room], &case.arena[..], "the arena after the call: {context}");
                    assert_eq!(out[2..], [UNWRITTEN as usize; 2], "nothing else is written: {context}");
                }
                Ask::Caret { text, caret, anchor, marked } => {
                    let (start, end) = marked.map_or((0, 0), |(start, end)| (start, end));
                    let status = (inaug.caret)(
                        text.as_ptr(),
                        text.len(),
                        *caret,
                        *anchor,
                        usize::from(marked.is_some()),
                        start,
                        end,
                        out.as_mut_ptr(),
                    );
                    assert_eq!(status, 0, "the code: {context}");
                    let written: [u64; 4] = out.map(|word| word as u64);
                    assert_eq!(written, case.words, "the caret, the anchor and the range: {context}");
                }
            }
        }
    });
    println!("{cases} cases of the hidden text of a field compared: every byte of the text in an arena that holds the same bytes, and the caret, the anchor and a range placed on the same bytes.");
}
