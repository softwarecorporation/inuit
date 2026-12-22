//! Compare the x86_64 guest entry point with the Rust C ABI, including untouched bytes.

#[path = "common/edit_entry.rs"]
mod edit_entry;

#[path = "common/guest.rs"]
mod guest;

fn cases() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(6u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    // Kind 6 starts with two zero report words and compares exactly `room` bytes.
    let count = edit_entry::for_each([0; 4], |case, (code, report, out)| {
        let edit_entry::Case { op, extend, caret, anchor, text, inserted, room, null, two_gigabytes } = case;
        for n in [op, extend, caret, anchor, text.len() as u32, inserted.len() as u32, room as u32, null as u32 | if two_gigabytes { 32 } else { 0 }] {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(text);
        bytes.extend_from_slice(inserted);
        bytes.resize(bytes.len() + room, edit_entry::FILL);
        bytes.extend(i64::from(code).to_le_bytes());
        for n in report {
            bytes.extend(n.to_le_bytes());
        }
        bytes.extend_from_slice(&out[..room]);
    });
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

#[test]
fn guest_edit_matches_rust() {
    guest::compare("edit", std::iter::once_with(cases));
}
