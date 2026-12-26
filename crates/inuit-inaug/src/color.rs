//! The binding of `inaug/scene/color.in`. Colours are nonnegative 64-bit integers
//! so that `-1` can stand for an invalid notation.

/// The functions of `inaug/scene/color.in`, each with the C calling convention.
pub struct Color {
    /// Packs four channels in the range 0 to 255 as `0xRRGGBBAA`.
    pub rgba: unsafe extern "C" fn(red: i64, green: i64, blue: i64, alpha: i64) -> i64,
    /// The low byte of the colour.
    pub alpha: unsafe extern "C" fn(color: i64) -> i64,
    /// Reads a colour, or returns -1. The text need not be UTF-8.
    ///
    /// # Safety
    /// The `len` bytes at `text` must be readable for the duration of the call.
    /// The reader reads one byte at a time and nothing beyond them.
    pub from_hex: unsafe extern "C" fn(text: *const u8, len: usize) -> i64,
}

/// Default background of a pressed control without an explicit active style.
pub fn pressed_ink(fill: u32) -> u32 {
    #[cfg(inauguration_color)]
    if color().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-color-pressed"]
            safe fn pressed(fill: i64) -> i64;
        }
        return pressed(fill.into()) as u32;
    }
    let [r, g, b, a] = fill.to_be_bytes();
    if a == 0 { return 38; }
    let darken = |v: u8| ((u16::from(v) * 88 + 50) / 100) as u8;
    u32::from_be_bytes([darken(r), darken(g), darken(b), a])
}

/// Derive a selection highlight or default placeholder from the field's text colour.
pub fn field_ink(ink: u32, selection: bool) -> u32 {
    #[cfg(inauguration_color)]
    if color().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-color-field"]
            fn field(ink: i64, selection: i64) -> i64;
        }
        // SAFETY: both inputs are scalars and the result fits in one RGBA word.
        return unsafe { field(ink.into(), selection.into()) } as u32;
    }
    let divisor = if selection { 4 } else { 2 };
    (ink & 0xffff_ff00) | ((ink & 255) / divisor).max(1)
}

/// Apply group opacity to straight SVG pixels drawn over clear black.
pub fn svg_opacity(pixels: &mut [u8], opacity: f64) {
    #[cfg(all(inauguration_color, target_endian = "little"))]
    if pixels.len() >= 64 * 1024 && color().is_some() && (0.0..=1.0).contains(&opacity) {
        unsafe extern "C" {
            #[link_name = "inuit-color-svg-masks"]
            fn map(table: *mut u32, bits: u64) -> usize;
        }
        let mut table = [0u32; 256];
        // SAFETY: the function writes exactly 256 four-byte masks into the table.
        unsafe { map(table.as_mut_ptr(), opacity.to_bits()) };
        let apply = |p: &mut [u8; 4]| {
            let mask = table[usize::from(p[3])];
            *p = ((u32::from_le_bytes(*p) | 0xff00_0000) & mask).to_le_bytes();
        };
        // Many SVG groups touch only a small part of the surface.
        let (blocks, tail) = pixels.as_chunks_mut::<64>();
        for block in blocks {
            if *block != [0; 64] {
                block.as_chunks_mut::<4>().0.iter_mut().for_each(apply);
            }
        }
        tail.as_chunks_mut::<4>().0.iter_mut().for_each(apply);
        return;
    }
    for pixel in pixels.as_chunks_mut::<4>().0 {
        if pixel[3] == 0 {
            continue;
        }
        let scaled = f64::from(pixel[3]) * opacity;
        if scaled < 0.5 {
            *pixel = [0; 4];
        } else {
            pixel[3] = (scaled + 0.5) as u8;
        }
    }
}

/// Apply opacity in place to the complete straight RGBA pixels of a glyph.
pub fn fade_rgba(pixels: &mut [u8], opacity: u8) {
    #[cfg(all(inauguration_color, target_endian = "little"))]
    if color().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-color-fade"]
            fn fade(pixels: *mut u8, count: usize, opacity: usize) -> usize;
        }
        // SAFETY: the function borrows complete RGBA pairs and an optional final pixel.
        unsafe { fade(pixels.as_mut_ptr(), pixels.len() / 4, opacity.into()) };
        return;
    }
    for pixel in pixels.chunks_exact_mut(4) {
        pixel[3] = ((u16::from(pixel[3]) * u16::from(opacity) + 127) / 255) as u8;
    }
}

/// Exact multiplier for the 23-bit fixed-point box average (radius 0–64).
pub fn blur_scale(radius: u32) -> u32 {
    #[cfg(inauguration_color)]
    if color().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-color-blur-scale"]
            safe fn scale(radius: i64) -> i64;
        }
        return scale(radius.into()) as u32;
    }
    (1u64 << 23).div_ceil(2 * u64::from(radius) + 1) as u32
}

/// A blur tile (at most 448 square) and its longest filter line.
pub fn blur_bytes(side: usize, width: usize, height: usize) -> usize {
    #[cfg(inauguration_color)]
    if color().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-color-blur-bytes"]
            safe fn bytes(side: usize, width: usize, height: usize) -> usize;
        }
        return bytes(side, width, height);
    }
    let (w, h) = (width.min(side), height.min(side));
    4 * (w * h + w.max(h))
}

/// Uniform result of all six passes when every box covers the entire input.
pub fn blur_covered(pixels: &[[u8; 4]], width: usize, radius: u32, scale: u64) -> Option<[u8; 4]> {
    #[cfg(all(inauguration_color, target_endian = "little", target_pointer_width = "64"))]
    if color().is_some() && width != 0 && pixels.len().is_multiple_of(width) {
        let height = pixels.len() / width;
        if radius > 64 || width.max(height) > radius as usize + 1 { return None; }
        unsafe extern "C" {
            #[link_name = "inuit-color-blur-covered"]
            fn covered(pixels: *const [u8; 4], width: usize, height: usize, radius: u64, scale: u64) -> u64;
        }
        // SAFETY: The complete packed rows are readable, including the final pixel.
        let value = unsafe { covered(pixels.as_ptr(), width, height, radius.into(), scale) };
        return Some((value as u32).to_le_bytes());
    }
    let _ = (pixels, width, radius, scale);
    None
}

/// Lines whose filtered pixels can still reach the output of a blur tile.
pub fn blur_lines(
    first: i32,
    last: i32,
    length: usize,
    radius: u32,
    remaining: usize,
) -> core::ops::Range<usize> {
    #[cfg(inauguration_color)]
    if color().is_some() {
        unsafe extern "C" {
            #[link_name = "inuit-color-blur-lines"]
            safe fn lines(
                first: i64,
                last: i64,
                length: usize,
                radius: i64,
                remaining: usize,
            ) -> usize;
        }
        let range = lines(first.into(), last.into(), length, radius.into(), remaining);
        return (range & 0xffff)..(range >> 16);
    }
    let reach = radius as i32 * remaining as i32;
    (first - reach).max(0) as usize..((last + reach).max(0) as usize).min(length)
}

impl Color {
    /// Reads a colour written as `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa` or
    /// `transparent`, as `from_hex` does in the Rust. Gives `None` when the
    /// text names none.
    pub fn from_hex_of(&self, text: &str) -> Option<u32> {
        // SAFETY: the reader is lent the bytes of the text, and reads no byte beyond them.
        let color = unsafe { (self.from_hex)(text.as_ptr(), text.len()) };
        (color >= 0).then_some(color as u32)
    }
}

/// The functions of `inaug/scene/color.in`, or `None` without the library.
#[cfg(inauguration_color)]
pub fn color() -> Option<&'static Color> {
    unsafe extern "C" {
        #[link_name = "inuit-color-rgba"]
        fn rgba(red: i64, green: i64, blue: i64, alpha: i64) -> i64;
        #[link_name = "inuit-color-alpha"]
        fn alpha(color: i64) -> i64;
        #[link_name = "inuit-color-from-hex"]
        fn from_hex(text: *const u8, len: usize) -> i64;
    }
    static COLOR: Color = Color {
        rgba,
        alpha,
        from_hex,
    };
    crate::given(&COLOR)
}

#[cfg(not(inauguration_color))]
pub fn color() -> Option<&'static Color> {
    None
}
