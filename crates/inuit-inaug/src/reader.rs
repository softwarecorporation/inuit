//! The sibling test in `inaug/accessibility/reader.in`. Each entry holds the first
//! position of its key, or the list length when there is no key.
pub fn reader_unique(first: &[usize], unique: &mut [usize]) {
    unique.copy_from_slice(first);
    reader_unique_in_place(unique);
}

/// Replace first-sibling positions with uniqueness flags in the same buffer.
#[doc(hidden)]
pub fn reader_unique_in_place(unique: &mut [usize]) {
    #[cfg(inauguration_reader)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-reader-unique"]
            fn mark(first: *const usize, count: usize, unique: *mut usize) -> usize;
        }
        // SAFETY: each slot is read before writing it or an earlier slot.
        let words = unique.as_mut_ptr();
        unsafe { mark(words, unique.len(), words); }
        return;
    }
    for i in 0..unique.len() {
        let earlier = unique[i];
        unique[i] = usize::from(i == earlier);
        if earlier < i { unique[earlier] = 0; }
    }
}

#[test]
fn missing_key_does_not_touch_guard_words() {
    let mut words = [17, 9, 9, 9, 9, 23];
    reader_unique(&[0, usize::MAX, 2, 0], &mut words[1..5]);
    assert_eq!(words, [17, 0, 0, 1, 0, 23]);
    let mut siblings = [17, 0, 1, 0, 3, 1, 0, 6, usize::MAX, 23];
    reader_unique_in_place(&mut siblings[1..9]);
    assert_eq!(siblings, [17, 0, 0, 0, 1, 0, 0, 1, 0, 23]);
    reader_unique_in_place(&mut []);
}

/// Which exact matches may inherit an action within this node.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReaderRetention { None, Distinct, All }

pub fn reader_retention(changed: bool, depth: usize, keyed: usize) -> ReaderRetention {
    use ReaderRetention::*;
    #[cfg(inauguration_reader)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-reader-retention"]
            safe fn retention(changed: usize, depth: usize, keyed: usize) -> usize;
        }
        return match retention(changed.into(), depth, keyed) {
            2 => All,
            1 => Distinct,
            _ => None,
        };
    }
    if !changed { All } else if depth == keyed { Distinct } else { None }
}

/// Whether an otherwise matching control can inherit the previous action.
pub fn reader_keep(changed: bool, depth: usize, keyed: usize) -> bool {
    reader_retention(changed, depth, keyed) != ReaderRetention::None
}

#[test]
fn repeated_anchors_need_unchanged_data_even_in_fully_keyed_scopes() {
    use ReaderRetention::*;
    for (changed, depth, keyed, expected) in [
        (false, 2, 1, All), (false, 2, 2, All), (true, 2, 2, Distinct),
        (true, 0, 0, Distinct), (true, 2, 1, None),
    ] {
        assert_eq!(reader_retention(changed, depth, keyed), expected);
        assert_eq!(reader_keep(changed, depth, keyed), expected != None);
    }
}
