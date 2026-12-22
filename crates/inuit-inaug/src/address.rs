//! The binding of `inaug/address.in`, the addresses of the items of a list.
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
/// Lend an arena, two writable words at `out`, and for each piece its address
/// and `2 * count` readable words at `parts`.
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

/// The functions of `inaug/address.in`, each with the C calling convention.
pub struct Address {
    pub decimal: Decimal,
    pub concat: Concat,
    pub item: Item,
    pub unnamed: Unnamed,
    // Internal branches have no relocations. Keep every helper in place even
    // though Rust never calls it directly.
    called: [unsafe extern "C" fn(); 11],
}

impl Address {
    /// How many functions of `inaug/address.in` this binding names, which keeps
    /// them all for the linker.
    pub fn kept(&self) -> usize {
        4 + self.called.len()
    }
}

/// The functions of `inaug/address.in`, or `None` without the library.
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
        #[link_name = "address-bracket"]
        fn bracket();
        #[link_name = "address-copy"]
        fn copy();
        #[link_name = "address-digits"]
        fn digits();
        #[link_name = "address-div-ten"]
        fn div_ten();
        #[link_name = "address-dot"]
        fn dot();
        #[link_name = "address-hash"]
        fn hash();
        #[link_name = "address-inner"]
        fn inner();
        #[link_name = "address-mod-ten"]
        fn mod_ten();
        #[link_name = "address-number"]
        fn number();
        #[link_name = "address-take"]
        fn take();
        #[link_name = "address-room"]
        fn room();
    }
    static ADDRESS: Address = Address {
        decimal,
        concat,
        item,
        unnamed,
        called: [
            bracket, copy, digits, div_ten, dot, hash, inner, mod_ten, number, room, take,
        ],
    };
    crate::given(&ADDRESS)
}

#[cfg(not(inauguration_address))]
pub fn address() -> Option<&'static Address> {
    None
}
