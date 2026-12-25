use inuit_core::{
    edit::{self, Field, Move},
    scratch::Scratch,
    tree::Selection,
};
use std::hint::black_box;

#[path = "../../crates/inuit-inaug/utf8.rs"]
mod utf8;

// Three consecutive text snapshots (Aé界Z, A界Z, AZ), then six byte offsets.
pub const SIZE: usize = 7 + 5 + 2 + 6;

unsafe extern "C" {
    fn zig_edit(text: *const u8, inserted: *const u8, out: *mut u8);
    fn in_edit(
        text: *const u8,
        inserted: *const u8,
        out: *mut u8,
        caret: *mut usize,
        anchor: *mut usize,
    ) -> usize;
}

pub fn run(lang: usize, out: &mut [u8]) {
    let out = &mut out[..SIZE];
    let text = black_box("A文Z");
    let inserted = black_box("é界");
    match lang {
        0 => {
            let (bytes, offsets) = out.split_at_mut(SIZE - 6);
            let mut scratch = Scratch::new(bytes);
            let field = Field {
                text,
                selection: Selection {
                    anchor: 1,
                    caret: 4,
                },
            };
            let mut field = edit::insert(&field, inserted, &mut scratch).unwrap();
            offsets[0] = field.selection.caret as u8;
            for (slot, direction) in
                offsets[1..4]
                    .iter_mut()
                    .zip([Move::Backward, Move::Backward, Move::Forward])
            {
                field = edit::move_caret(&field, direction, false);
                *slot = field.selection.caret as u8;
            }
            field = edit::delete_backward(&field, &mut scratch).unwrap();
            offsets[4] = field.selection.caret as u8;
            field = edit::delete_forward(&field, &mut scratch).unwrap();
            offsets[5] = field.selection.caret as u8;
        }
        // Both entries read the two fixed five-byte inputs and write SIZE bytes.
        1 => unsafe { zig_edit(text.as_ptr(), inserted.as_ptr(), out.as_mut_ptr()) },
        2 => {
            let mut caret = 0;
            let mut anchor = 0;
            // SAFETY: the two selection words are disjoint from all three spans.
            let status = unsafe {
                in_edit(
                    text.as_ptr(),
                    inserted.as_ptr(),
                    out.as_mut_ptr(),
                    &mut caret,
                    &mut anchor,
                )
            };
            assert_eq!(status, 0);
        }
        _ => panic!("unknown language {lang}"),
    }
}
