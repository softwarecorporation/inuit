//! The binding of `inaug/data/address.in`, the addresses of the items of a list.
//!
//! Each function writes a text to an arena that [`crate::arena`] gives, and
//! takes two words at `out`. It returns 0 with the address of the text in
//! `out[0]` and its length in bytes in `out[1]`. It returns 3 when the arena has
//! not the room, with 0 in `out[0]` and the size the arena needed in `out[1]`.

/// Writes `value` as text, as `decimal` does in the Rust.
///
/// # Safety
///
/// Lend an arena set up by [`crate::Arena::start`] and two writable words at
/// `out`.
pub type Decimal = unsafe extern "C" fn(arena: *mut usize, value: usize, out: *mut usize) -> usize;

/// Joins `count` pieces of text, each given by two words at `parts`: its
/// address and its length. The pieces need not be UTF-8.
///
/// # Safety
///
/// Lend an arena, two writable words at `out` and `2 * count` readable words
/// at `parts`. Each length must fit `isize`. The source bytes need only be
/// readable if the complete join fits the remaining arena.
pub type Concat = unsafe extern "C" fn(
    arena: *mut usize,
    parts: *const usize,
    count: usize,
    out: *mut usize,
) -> usize;

/// Names the item at `position` of a list, as `item_address` does in the Rust.
///
/// # Safety
///
/// Lend an arena, `len` readable bytes at `list` and two writable words at
/// `out`.
pub type Item = unsafe extern "C" fn(
    arena: *mut usize,
    list: *const u8,
    len: usize,
    position: usize,
    out: *mut usize,
) -> usize;

/// Gives a node without a name of its own one, as `name_without_one` does in
/// the Rust. Outside a loop `turned` is 0. In a loop it is not 0, `list` and
/// `len` name the list, `position` is the item, and `alone` is not 0 when the
/// node is the only child of the body.
///
/// # Safety
///
/// Lend an arena, `len` readable bytes at `list` and two writable words at
/// `out`.
pub type Unnamed = unsafe extern "C" fn(
    arena: *mut usize,
    index: usize,
    turned: usize,
    list: *const u8,
    len: usize,
    position: usize,
    alone: usize,
    out: *mut usize,
) -> usize;

/// The functions of `inaug/data/address.in`, each with the C calling convention.
pub struct Address {
    pub decimal: Decimal,
    pub concat: Concat,
    pub item: Item,
    pub unnamed: Unnamed,
}

/// The functions of `inaug/data/address.in`, or `None` without the library.
#[cfg(inauguration_address)]
pub fn address() -> Option<&'static Address> {
    unsafe extern "C" {
        #[link_name = "inuit-address-decimal"]
        fn decimal(arena: *mut usize, value: usize, out: *mut usize) -> usize;
        #[link_name = "inuit-address-concat"]
        fn concat(arena: *mut usize, parts: *const usize, count: usize, out: *mut usize) -> usize;
        #[link_name = "inuit-address-item"]
        fn item(
            arena: *mut usize,
            list: *const u8,
            len: usize,
            position: usize,
            out: *mut usize,
        ) -> usize;
        #[link_name = "inuit-address-unnamed"]
        fn unnamed(
            arena: *mut usize,
            index: usize,
            turned: usize,
            list: *const u8,
            len: usize,
            position: usize,
            alone: usize,
            out: *mut usize,
        ) -> usize;
    }
    static ADDRESS: Address = Address {
        decimal,
        concat,
        item,
        unnamed,
    };
    crate::given(&ADDRESS)
}

#[cfg(not(inauguration_address))]
pub fn address() -> Option<&'static Address> {
    None
}
