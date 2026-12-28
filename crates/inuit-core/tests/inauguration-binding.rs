//! Compares the steps of a binding as Rust reads them and as Inauguration does.
//!
//! `inaug/data/binding.in` holds `parse_step` and `is_path` of `inuit_core::lower`
//! written in Inauguration. When the build of `inuit-inaug` has compiled its
//! library, it is linked here and both functions are called through C
//! with the same texts as the Rust functions, over the cases of
//! `common/binding_steps.rs`: every text of up to five pieces from ten and of
//! up to four pieces from eighteen, every character of ASCII in the places that
//! matter, every character of whitespace, every position around the largest
//! word, long names and paths, and 150,000 texts from a fixed seed. The kind of
//! the step, the length of its name, its position and whether the text is a
//! plain path must be the same, and a word that the Rust leaves without a value
//! must not be written. Without the library the test prints one line and
//! passes.

#[path = "common/binding_steps.rs"]
mod binding_steps;

use binding_steps::UNWRITTEN;

#[test]
fn plain_string_candidates_include_the_closing_quote() {
    let Some(binding) = inuit_inaug::binding() else { return };
    let data = r#"{"é":"à"}"#.as_bytes();
    // The two edits can share the first byte of a multibyte scalar.
    assert!(!binding.candidate(data, 3));
    assert!(binding.candidate(data, 8));
    assert!(binding.candidate(br#"{"label":"A",":k":0}"#, 11));
    assert!(!binding.candidate(br#"{"x":1,"key" :0}"#, 8));
    assert!(!binding.candidate(br#"{"x":"a\nb"}"#, 6));
    let long = format!(r#"{{"x":"{}"}}"#, "z".repeat(256));
    assert!(binding.candidate(long.as_bytes(), 6));
    for at in [data.len(), data.len() + 1, usize::MAX] {
        assert!(!binding.candidate(data, at));
    }
}

#[test]
fn malformed_replacements_leave_all_bindings_intact() {
    let Some(binding) = inuit_inaug::binding() else { return };
    let old = br#"["cat","dog"]"#;
    for body in [&b"\x80"[..], b"\xc0\x80", b"\xed\xa0\x80", b"\xf4\x90\x80\x80", b"prefix\xf0\x9f\x92"] {
        let data = [&old[..2], body, &old[5..]].concat();
        let mut pairs = [[2, 3], [7, 3], [2, 3]];
        assert!(!binding.rebind(old, &data, &mut pairs));
        assert_eq!(pairs, [[2, 3], [7, 3], [2, 3]]);
        assert_eq!(binding.replacement(&old[5..], &data[2..]), None);
    }
}

#[test]
fn word_comparisons_check_every_prefix_and_suffix_byte() {
    let Some(binding) = inuit_inaug::binding() else { return };
    for padding in 0..16 {
        let old = format!("[\"{}\",\"cat\",\"abcdefghijklmnop\"]", "x".repeat(padding));
        let start = old.find("cat").unwrap();
        let suffix = &old.as_bytes()[start + 3..];
        for end in 0..=old.len() {
            let short = &old.as_bytes()[..end];
            assert_eq!(binding.prefix(short, old.as_bytes()), end);
            assert_eq!(binding.prefix(old.as_bytes(), short), end);
        }
        for invalid in ["", "a\nb", "a\\b", "a\"b", "\0"] {
            let data = old.replace("cat", invalid);
            assert_eq!(binding.replacement(suffix, &data.as_bytes()[start..]), None);
        }
        for replacement in ["car", "c", "catapult", "猫"] {
            let data = old.replace("cat", replacement);
            assert_eq!(binding.replacement(suffix, &data.as_bytes()[start..]), Some(replacement.as_bytes()));
            let mut pair = [[start, 3]];
            assert!(binding.rebind(old.as_bytes(), data.as_bytes(), &mut pair));
            assert_eq!(pair, [[start, replacement.len()]]);
            for i in (0..start).chain(start + replacement.len()..data.len()) {
                let mut changed = data.as_bytes().to_vec();
                changed[i] ^= 1;
                assert_eq!(binding.prefix(data.as_bytes(), &changed), i);
                if i >= start { assert_eq!(binding.replacement(suffix, &changed[start..]), None); }
                let mut pair = [[start, 3]];
                assert!(!binding.rebind(old.as_bytes(), &changed, &mut pair));
                assert_eq!(pair, [[start, 3]]);
            }
        }
    }
}

#[test]
fn steps_of_a_binding_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::binding() else {
        println!("inauguration: the library of inaug/data/binding.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };

    let mut name = UNWRITTEN as usize;
    let mut position = UNWRITTEN as usize;
    let cases = binding_steps::for_each(|case| {
        name = UNWRITTEN as usize;
        position = UNWRITTEN as usize;
        // SAFETY: the text is readable for its length, and the two words are
        // writable and separate from it.
        let (kind, path) = unsafe {
            let kind = (inaug.parse_step)(case.text.as_ptr(), case.text.len(), &mut name, &mut position);
            (kind, (inaug.is_path)(case.text.as_ptr(), case.text.len()))
        };
        let context = case.describe();
        assert_eq!(kind as u64, case.kind, "the kind of the step: {context}");
        assert_eq!(name as u64, case.name, "the length of the name: {context}");
        assert_eq!(position as u64, case.position, "the position: {context}");
        assert_eq!(path as u64, case.path, "whether it is a plain path: {:?}", case.text);
    });
    println!("{cases} cases of the steps of a binding compared: the kind of the step, the length of its name, its position and whether the text is a plain path.");
}
