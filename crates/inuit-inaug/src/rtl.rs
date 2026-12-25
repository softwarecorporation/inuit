//! Field ordering and alignment in `inaug/layout/rtl.in`.
use crate::Cell;

#[cfg(inauguration_rtl)]
unsafe extern "C" {
    #[link_name = "inuit-layout-field-order"]
    fn field_order(cells: *mut Cell, count: usize, levels: *const u8, stride: usize);
    #[link_name = "inuit-layout-rtl-origin"]
    fn rtl_origin(text: *const u8, len: usize, space: usize, tracking: usize) -> usize;
}

// Bind slice reversal so the language never has to copy a Cell's padding.
#[cfg(inauguration_rtl)]
#[unsafe(export_name = "inuit-reverse-cells")]
unsafe extern "C" fn inuit_reverse_cells(cells: *mut Cell, first: usize, end: usize) {
    // SAFETY: field_order supplies a nonempty range within its exclusive slice.
    unsafe { core::slice::from_raw_parts_mut(cells.add(first), end - first) }.reverse();
}

/// Reorder resolved field cells in place, or leave them untouched for Rust.
#[cfg(inauguration_rtl)]
pub fn field_order_of(cells: &mut [Cell]) -> Option<()> {
    crate::given(&())?;
    let base = cells.as_mut_ptr();
    let levels = base.cast::<u8>().wrapping_add(core::mem::offset_of!(Cell, level));
    // SAFETY: the strided level view is read only between reversals.
    unsafe { field_order(base, cells.len(), levels, size_of::<Cell>()) };
    Some(())
}

#[cfg(not(inauguration_rtl))]
pub fn field_order_of(_: &mut [Cell]) -> Option<()> { None }

#[cfg(inauguration_rtl)]
pub fn rtl_origin_of(text: &str, space: f32, tracking: f32) -> Option<f32> {
    crate::given(&())?;
    // SAFETY: the backward scan stops at the beginning of this byte slice.
    let bits = unsafe { rtl_origin(text.as_ptr(), text.len(), space.to_bits() as usize, tracking.to_bits() as usize) };
    Some(f32::from_bits(bits as u32))
}

#[cfg(not(inauguration_rtl))]
pub fn rtl_origin_of(_: &str, _: f32, _: f32) -> Option<f32> { None }
