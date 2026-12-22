//! The binding of `inaug/color.in`. Colours are nonnegative 64-bit integers
//! so that `-1` can stand for an invalid notation.

/// The functions of `inaug/color.in`, each with the C calling convention.
pub struct Color {
    /// Packs four channels in the range 0 to 255 as `0xRRGGBBAA`.
    pub rgba: unsafe extern "C" fn(red: i64, green: i64, blue: i64, alpha: i64) -> i64,
    /// The low byte of the colour.
    pub alpha: unsafe extern "C" fn(color: i64) -> i64,
    /// Reads a colour, or returns -1. The text need not be UTF-8.
    ///
    /// # Safety
    /// Every aligned eight-byte word intersecting the `len` bytes at `text`
    /// must be readable for the duration of the call.
    pub from_hex: unsafe extern "C" fn(text: *const u8, len: usize) -> i64,
    // Internal branches have no relocations. Keep the byte reader in place
    // even though Rust never calls it directly.
    called: [unsafe extern "C" fn(p: *const u8) -> i64; 1],
}

impl Color {
    /// How many functions the binding keeps for the linker.
    pub fn kept(&self) -> usize {
        3 + self.called.len()
    }
}

/// The functions of `inaug/color.in`, or `None` without the library.
#[cfg(inauguration_color)]
pub fn color() -> Option<&'static Color> {
    unsafe extern "C" {
        #[link_name = "inuit-color-rgba"]
        fn rgba(red: i64, green: i64, blue: i64, alpha: i64) -> i64;
        #[link_name = "inuit-color-alpha"]
        fn alpha(color: i64) -> i64;
        #[link_name = "inuit-color-from-hex"]
        fn from_hex(text: *const u8, len: usize) -> i64;
        #[link_name = "color-byte-at"]
        fn color_byte_at(p: *const u8) -> i64;
    }
    static COLOR: Color = Color {
        rgba,
        alpha,
        from_hex,
        called: [color_byte_at],
    };
    crate::given(&COLOR)
}

#[cfg(not(inauguration_color))]
pub fn color() -> Option<&'static Color> {
    None
}
