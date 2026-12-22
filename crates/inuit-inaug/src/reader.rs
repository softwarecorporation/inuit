//! The sibling test in `inaug/accessibility/reader.in`. Each entry holds the first
//! position of its key, or the list length when there is no key.
pub fn reader_unique(first: &[usize], unique: &mut [usize]) {
    assert_eq!(first.len(), unique.len());
    #[cfg(inauguration_reader)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-reader-unique"]
            fn mark(first: *const usize, count: usize, unique: *mut usize) -> usize;
        }
        // SAFETY: both slices have count words. The library only writes
        // the current index or a nonnegative, strictly earlier one.
        unsafe { mark(first.as_ptr(), first.len(), unique.as_mut_ptr()); }
        return;
    }
    for (i, &earlier) in first.iter().enumerate() {
        unique[i] = usize::from(i == earlier);
        if earlier < i { unique[earlier] = 0; }
    }
}

#[test]
fn missing_key_does_not_touch_guard_words() {
    let mut words = [17, 9, 9, 9, 9, 23];
    reader_unique(&[0, usize::MAX, 2, 0], &mut words[1..5]);
    assert_eq!(words, [17, 0, 0, 1, 0, 23]);
}

/// Whether an otherwise matching control can inherit the previous action.
pub fn reader_keep(changed: bool, depth: usize, keyed: usize) -> bool {
    #[cfg(inauguration_reader)]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-reader-keep"]
            safe fn keep(changed: usize, depth: usize, keyed: usize) -> usize;
        }
        return keep(changed.into(), depth, keyed) == 1;
    }
    !changed || depth == keyed
}
