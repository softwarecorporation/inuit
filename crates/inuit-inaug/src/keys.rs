//! The binding of `inaug/keys.in`, the names of the keys. A name is written
//! into memory the caller lends, because a library cannot hold read-only data
//! for the Mac.

/// Writes the name of a key to `out`, which has `room` bytes.
///
/// Returns the length of the name, or 0 when the code names no key. The name
/// is written only when `room` is at least its length, which is never more than
/// ten bytes.
///
/// # Safety
///
/// Lend `room` writable bytes at `out`.
pub type Naming = unsafe extern "C" fn(code: usize, out: *mut u8, room: usize) -> usize;

/// The functions of `inaug/keys.in`, each with the C calling convention.
pub struct Keys {
    /// The name of the key with a usage code of a keyboard, as `place` gives
    /// it in the Rust.
    pub place: Naming,
    /// The name of a key that modifies others, as `modifier` gives it.
    pub modifier: Naming,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 6],
}

impl Keys {
    /// How many functions of `inaug/keys.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        2 + self.called.len()
    }
}

/// The functions of `inaug/keys.in`, or `None` without the library.
#[cfg(inauguration_keys)]
pub fn keys() -> Option<&'static Keys> {
    unsafe extern "C" {
        #[link_name = "inuit-key-place"]
        fn place(code: usize, out: *mut u8, room: usize) -> usize;
        #[link_name = "inuit-key-modifier"]
        fn modifier(code: usize, out: *mut u8, room: usize) -> usize;
        #[link_name = "key-bytes"]
        fn bytes();
        #[link_name = "key-write"]
        fn write();
        #[link_name = "key-place-head"]
        fn place_head();
        #[link_name = "key-place-tail"]
        fn place_tail();
        #[link_name = "key-modifier-head"]
        fn modifier_head();
        #[link_name = "key-modifier-tail"]
        fn modifier_tail();
    }
    static KEYS: Keys = Keys {
        place,
        modifier,
        called: [
            bytes,
            write,
            place_head,
            place_tail,
            modifier_head,
            modifier_tail,
        ],
    };
    crate::given(&KEYS)
}

#[cfg(not(inauguration_keys))]
pub fn keys() -> Option<&'static Keys> {
    None
}
