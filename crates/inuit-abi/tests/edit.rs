//! Editing the text of a field through the C interface, as a guest with no
//! allocator does it.

use inuit_abi::{edit, inuit_edit, EditReport, EditRequest, INVALID, NO_ROOM, OK};

/// Runs one edit with the text on the heap, as a guest would with its own buffer.
fn run(text: &str, caret: u32, anchor: u32, op: u32, inserted: &str, extend: u32, room: usize) -> (u32, EditReport, Vec<u8>) {
    run_bytes(text.as_bytes(), caret, anchor, op, inserted, extend, room)
}

/// Runs one edit over bytes that need not be UTF-8.
fn run_bytes(text: &[u8], caret: u32, anchor: u32, op: u32, inserted: &str, extend: u32, room: usize) -> (u32, EditReport, Vec<u8>) {
    let mut out = vec![0u8; room];
    let mut report = EditReport { code: 0, needed: 0, caret: 0, anchor: 0 };
    let request = EditRequest {
        text: text.as_ptr(),
        text_len: text.len() as u32,
        caret,
        anchor,
        op,
        inserted: inserted.as_ptr(),
        inserted_len: inserted.len() as u32,
        extend,
        out: if room == 0 { std::ptr::null_mut() } else { out.as_mut_ptr() },
        out_len: room as u32,
    };
    // SAFETY: every buffer is alive and as long as its length says.
    let code = unsafe { inuit_edit(&request, &mut report) };
    (code, report, out)
}

#[test]
fn edits_snap_incoming_positions_and_keep_joined_emoji_whole() {
    let (code, report, _) = run("e\u{301}👍🏽", 1, 7, edit::MOVE_FORWARD, "", 1, 11);
    assert_eq!((code, report.caret, report.anchor), (OK, 3, 3));
    let (code, report, out) = run("e\u{301}👍🏽", 7, 1, edit::INSERT, "x", 0, 12);
    assert_eq!((code, report.caret, report.anchor), (OK, 1, 1));
    assert_eq!(&out[..report.needed as usize], "x👍🏽".as_bytes());
    let (code, report, out) = run("👩👧", 4, 4, edit::INSERT, "\u{200d}", 0, 11);
    assert_eq!((code, report.caret, report.anchor), (OK, 11, 11));
    assert_eq!(&out[..report.needed as usize], "👩‍👧".as_bytes());
}

#[test]
fn typing_backspace_and_the_arrows_edit_a_field() {
    let (code, report, out) = run("files", 5, 5, edit::INSERT, "x", 0, 32);
    assert_eq!((code, report.code, report.needed, report.caret, report.anchor), (OK, OK, 6, 6, 6));
    assert_eq!(&out[..report.needed as usize], b"filesx", "the new text is at the start of the buffer");

    let (_, report, out) = run("files", 4, 2, edit::INSERT, "x", 0, 32);
    assert_eq!((String::from_utf8_lossy(&out[..report.needed as usize]).into_owned(), report.caret), ("fixs".to_string(), 3), "the selection is replaced whichever way it runs");

    let (_, report, out) = run("files", 5, 5, edit::DELETE_BACKWARD, "", 0, 32);
    assert_eq!((&out[..4], report.caret), (b"file".as_slice(), 4));
    let (_, _, out) = run("文件", 6, 6, edit::DELETE_BACKWARD, "", 0, 32);
    assert_eq!(&out[..3], "文".as_bytes(), "a character of three bytes goes whole");
    let (_, report, out) = run("files", 0, 0, edit::DELETE_FORWARD, "", 0, 32);
    assert_eq!((&out[..4], report.caret), (b"iles".as_slice(), 0));

    let (code, report, out) = run("files", 5, 5, edit::MOVE_BACKWARD, "", 1, 32);
    assert_eq!((code, report.caret, report.anchor), (OK, 4, 5), "with the selection extended the anchor stays");
    assert_eq!(&out[..5], b"files", "a move writes the text out unchanged");
    let (_, report, _) = run("files", 0, 0, edit::MOVE_TO_END, "", 0, 32);
    assert_eq!((report.caret, report.anchor), (5, 5), "an arrow with Command moves to an end of the text");
    let (_, report, _) = run("files", 2, 3, edit::SELECT_ALL, "", 0, 32);
    assert_eq!((report.caret, report.anchor), (5, 0));
}

#[test]
fn two_spans_that_together_are_too_long_for_the_report_are_refused_before_they_are_read() {
    // Two spans of 2 GiB together need more room than `needed` can name. Their
    // pointers are to nothing that is mapped: a path that read the spans
    // before it refused their lengths would die.
    let nothing = 1usize as *const u8;
    let mut report = EditReport { code: 0, needed: 0, caret: 0, anchor: 0 };
    let request = EditRequest {
        text: nothing,
        text_len: 0x8000_0000,
        caret: 0,
        anchor: 0,
        op: edit::INSERT,
        inserted: nothing,
        inserted_len: 0x8000_0000,
        extend: 0,
        out: std::ptr::null_mut(),
        out_len: 0,
    };
    // SAFETY: the pointers are to nothing that is mapped, which the call must leave alone.
    assert_eq!(unsafe { inuit_edit(&request, &mut report) }, INVALID);
    assert_eq!((report.code, report.needed), (INVALID, 0), "no room can be named for a text that cannot fit");
}

#[test]
fn a_buffer_too_small_is_reported_with_the_room_needed_and_nothing_is_written() {
    let mut out = vec![7u8; 3];
    let mut report = EditReport { code: 0, needed: 0, caret: 0, anchor: 0 };
    let text = "files";
    let request = EditRequest {
        text: text.as_ptr(),
        text_len: 6,
        caret: 5,
        anchor: 5,
        op: edit::INSERT,
        inserted: b"x".as_ptr(),
        inserted_len: 1,
        extend: 0,
        out: out.as_mut_ptr(),
        out_len: 3,
    };
    // SAFETY: every buffer is alive and as long as its length says.
    assert_eq!(unsafe { inuit_edit(&request, &mut report) }, NO_ROOM);
    assert_eq!((report.code, report.needed), (NO_ROOM, 7), "the room is the text and the inserted text together");
    assert_eq!(out, vec![7u8; 3], "nothing is written");
    let (code, _, written) = run(text, 5, 5, edit::INSERT, "x", 0, report.needed as usize);
    assert_eq!((code, &written[..6]), (OK, b"filesx".as_slice()), "a second call with that much room succeeds");

    let (code, _, _) = run("files", 5, 5, 99, "", 0, 32);
    assert_eq!(code, INVALID, "an operation that is not known is refused");
    let (code, _, _) = run("files", 5, 5, edit::MOVE_BACKWARD, "", 2, 32);
    assert_eq!(code, INVALID, "an extend flag that is not 0 or 1 is refused");
    let (code, _, _) = run_bytes(&[0xff], 1, 1, edit::MOVE_TO_START, "", 0, 32);
    assert_eq!(code, INVALID, "text that is not UTF-8 is refused");
    let mut report = EditReport { code: OK, needed: 1, caret: 1, anchor: 1 };
    // SAFETY: the null pointer is what is being tested.
    assert_eq!(unsafe { inuit_edit(std::ptr::null(), &mut report) }, INVALID);
    assert_eq!((report.code, report.needed), (OK, 1), "a null request leaves the report alone, as inuit_render does");
}
