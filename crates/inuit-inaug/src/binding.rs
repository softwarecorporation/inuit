//! The binding of `inaug/data/binding.in`, the steps of a binding. The text a
//! function reads must be UTF-8.

/// Reads one step of a binding from the `len` bytes at `text`.
///
/// Returns 0 when the step is not an address and writes nothing. Returns 1 for
/// a name, 2 for a name with a position in brackets and 3 for a position on its
/// own. For all three it writes the length of the name in bytes to `name_len`;
/// the name starts at the first byte of the step. For 2 and 3 it writes the
/// position to `position`.
///
/// # Safety
///
/// Lend `len` readable bytes at `text` and two writable words.
pub type Parsing = unsafe extern "C" fn(
    text: *const u8,
    len: usize,
    name_len: *mut usize,
    position: *mut usize,
) -> usize;

/// The functions of `inaug/data/binding.in`, each with the C calling convention.
pub struct Binding {
    values: unsafe extern "C" fn(*const u8, usize, usize) -> usize,
    loop_source: unsafe extern "C" fn(*const u8, usize, *const u8, *const u8, *const u8, *mut usize) -> usize,
    list_source: unsafe extern "C" fn(*const u8, usize, *const u8) -> usize,
    hole: unsafe extern "C" fn(*const u8, usize, *mut usize) -> usize,
    prefix: unsafe extern "C" fn(*const u8, usize, *const u8, usize) -> usize,
    candidate: unsafe extern "C" fn(*const u8, usize, usize) -> usize,
    replacement: unsafe extern "C" fn(*const u8, usize, *const u8, usize) -> usize,
    has_key: unsafe extern "C" fn(*const u8, usize, *const [usize; 2], usize) -> usize,
    edit: unsafe extern "C" fn(*const u8, usize, *const u8, usize, *mut [usize; 2], usize) -> isize,
    rebind: unsafe extern "C" fn(*const u8, usize, *const u8, usize, *mut [usize; 2], usize) -> usize,
    /// Reads one step of a binding, as `parse_step` does in the Rust.
    pub parse_step: Parsing,
    /// 1 when the `len` bytes at `text` are a plain path with whitespace
    /// allowed at either end, as `is_path` says in the Rust, and 0 otherwise.
    pub is_path: unsafe extern "C" fn(text: *const u8, len: usize) -> usize,
}

impl Binding {
    /// The suffix after selecting the original value of each enumerated pair.
    pub fn value_suffix<'a>(&self, text: &'a str, pairs: usize) -> Option<&'a str> {
        // SAFETY: the scanner reads only the borrowed span.
        let end = unsafe { (self.values)(text.as_ptr(), text.len(), pairs) };
        text.get(end..)
    }

    /// The position-preserving list expression and the number of index pairs around each item.
    pub fn loop_source<'a>(&self, text: &'a str) -> (&'a str, usize) {
        let mut pairs = 0;
        // SAFETY: the scanner borrows the text, three method names and a writable word.
        let end = unsafe {
            (self.loop_source)(text.as_ptr(), text.len(), b"iter()".as_ptr(), b"enumerate()".as_ptr(),
                               b"unwrap_or_default()".as_ptr(), &mut pairs)
        };
        (&text[..end], pairs)
    }

    /// The model expression beneath trailing iter() calls in a trimmed binding.
    pub fn list_source<'a>(&self, text: &'a str) -> &'a str {
        // SAFETY: both spans stay readable, including all six bytes of the method.
        let end = unsafe { (self.list_source)(text.as_ptr(), text.len(), b"iter()".as_ptr()) };
        &text[..end]
    }

    /// Byte range inside the first brace pair, ending at the string length
    /// if the opening brace has no matching close.
    pub fn action_hole(&self, text: &str) -> Option<core::ops::Range<usize>> {
        let mut end = text.len();
        // SAFETY: the scanner borrows the string bytes and one writable word.
        let open = unsafe { (self.hole)(text.as_ptr(), text.len(), &mut end) };
        (open < text.len()).then(|| open + 1..end)
    }

    /// Count matching bytes up to the shorter document's end.
    pub fn prefix(&self, old: &[u8], data: &[u8]) -> usize {
        // SAFETY: the function only reads the two borrowed spans.
        unsafe { (self.prefix)(old.as_ptr(), old.len(), data.as_ptr(), data.len()) }
    }

    /// Whether the edited byte could belong to a plain string value in this JSON object.
    pub fn candidate(&self, data: &[u8], diff: usize) -> bool {
        // SAFETY: the library checks the offset before reading the borrowed span.
        unsafe { (self.candidate)(data.as_ptr(), data.len(), diff) != 0 }
    }

    /// Find a nonempty, unescaped UTF-8 string before the unchanged JSON suffix.
    pub fn replacement<'a>(&self, suffix: &[u8], data: &'a [u8]) -> Option<&'a [u8]> {
        // SAFETY: the function only reads the two borrowed spans.
        let len = unsafe { (self.replacement)(suffix.as_ptr(), suffix.len(), data.as_ptr(), data.len()) };
        data.get(..len).filter(|s| !s.is_empty())
    }

    /// Whether a displayed value in compact JSON can change a reader key.
    pub fn has_key(&self, data: &[u8], pairs: &[[usize; 2]]) -> bool {
        // SAFETY: the scanner checks offsets against the lent document.
        unsafe { (self.has_key)(data.as_ptr(), data.len(), pairs.as_ptr(), pairs.len()) != 0 }
    }

    /// Move the borrowed ranges, returning the first use and whether it is a row key.
    pub fn edit(&self, old: &[u8], data: &[u8], pairs: &mut [[usize; 2]]) -> Option<(usize, bool)> {
        // SAFETY: both documents and the entire mutable pair table are lent.
        match unsafe { (self.edit)(old.as_ptr(), old.len(), data.as_ptr(), data.len(), pairs.as_mut_ptr(), pairs.len()) } {
            0 => None,
            n => Some((n.unsigned_abs() - 1, n < 0)),
        }
    }

    /// Move borrowed text ranges across a single plain string replacement.
    pub fn rebind(&self, old: &[u8], data: &[u8], pairs: &mut [[usize; 2]]) -> bool {
        // SAFETY: both slices and all pairs are lent for the duration of the call.
        unsafe { (self.rebind)(old.as_ptr(), old.len(), data.as_ptr(), data.len(), pairs.as_mut_ptr(), pairs.len()) == 1 }
    }

    /// Reads one step of a binding, as `parse_step` does in the Rust: a name
    /// and, when the step has a position in brackets or is a position on its
    /// own, that position. An empty name goes with a position on its own.
    /// Gives `None` for a malformed step.
    pub fn parse_step_of<'a>(&self, step: &'a str) -> Option<(&'a str, Option<usize>)> {
        let (mut name_len, mut position) = (0usize, 0usize);
        // SAFETY: the reader is lent the bytes of the step and two words.
        let code = unsafe { (self.parse_step)(step.as_ptr(), step.len(), &mut name_len, &mut position) };
        let name = step.get(..name_len)?;
        match code {
            1 => Some((name, None)),
            2 | 3 => Some((name, Some(position))),
            _ => None,
        }
    }

    /// True when the binding is a plain path with whitespace allowed at either
    /// end, as `is_path` says in the Rust.
    pub fn is_path_of(&self, path: &str) -> bool {
        // SAFETY: the reader is lent the bytes of the path.
        unsafe { (self.is_path)(path.as_ptr(), path.len()) == 1 }
    }
}

/// The functions of `inaug/data/binding.in`, or `None` without the library.
#[cfg(inauguration_binding)]
pub fn binding() -> Option<&'static Binding> {
    unsafe extern "C" {
        #[link_name = "inuit-binding-values"]
        fn values(text: *const u8, len: usize, pairs: usize) -> usize;
        #[link_name = "inuit-binding-loop"]
        fn loop_source(text: *const u8, len: usize, iter: *const u8, enumerate: *const u8,
                       unwrap: *const u8, pairs: *mut usize) -> usize;
        #[link_name = "inuit-binding-list-source"]
        fn list_source(text: *const u8, len: usize, iter: *const u8) -> usize;
        #[link_name = "inuit-binding-hole"]
        fn hole(text: *const u8, len: usize, end: *mut usize) -> usize;
        #[link_name = "inuit-binding-prefix"]
        fn prefix(old: *const u8, before: usize, data: *const u8, after: usize) -> usize;
        #[link_name = "inuit-binding-candidate"]
        fn candidate(data: *const u8, len: usize, diff: usize) -> usize;
        #[link_name = "inuit-binding-replacement"]
        fn replacement(suffix: *const u8, tail: usize, data: *const u8, remaining: usize) -> usize;
        #[link_name = "inuit-binding-has-key"]
        fn has_key(data: *const u8, len: usize, pairs: *const [usize; 2], count: usize) -> usize;
        #[link_name = "inuit-binding-edit"]
        fn edit(old: *const u8, before: usize, data: *const u8, after: usize, pairs: *mut [usize; 2], count: usize) -> isize;
        #[link_name = "inuit-binding-rebind"]
        fn rebind(old: *const u8, before: usize, data: *const u8, after: usize, pairs: *mut [usize; 2], count: usize) -> usize;
        #[link_name = "inuit-binding-parse-step"]
        fn parse_step(
            text: *const u8,
            len: usize,
            name_len: *mut usize,
            position: *mut usize,
        ) -> usize;
        #[link_name = "inuit-binding-is-path"]
        fn is_path(text: *const u8, len: usize) -> usize;
    }
    static BINDING: Binding = Binding {
        values,
        loop_source,
        list_source,
        hole,
        prefix,
        candidate,
        replacement,
        has_key,
        edit,
        rebind,
        parse_step,
        is_path,
    };
    crate::given(&BINDING)
}

#[cfg(not(inauguration_binding))]
pub fn binding() -> Option<&'static Binding> {
    None
}
