//! Borrowed command stream for `inaug/path.in`. Coordinates are signed
//! quarter pixels; the first word names the verb, followed by up to three pairs.

#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub struct PathCommand([i64; 7]);

impl PathCommand {
    pub const fn move_to(x: i64, y: i64) -> Self {
        Self([0, x, y, 0, 0, 0, 0])
    }
    pub const fn line_to(x: i64, y: i64) -> Self {
        Self([1, x, y, 0, 0, 0, 0])
    }
    pub const fn quadratic_to(control: [i64; 2], end: [i64; 2]) -> Self {
        Self([2, control[0], control[1], end[0], end[1], 0, 0])
    }
    pub const fn cubic_to(a: [i64; 2], b: [i64; 2], end: [i64; 2]) -> Self {
        Self([3, a[0], a[1], b[0], b[1], end[0], end[1]])
    }
    pub const fn close() -> Self {
        Self([4, 0, 0, 0, 0, 0, 0])
    }
    pub fn words(self) -> [i64; 7] {
        self.0
    }
}

/// The caller supplies the five words of the raster window and paint mode,
/// four words per temporary edge and one output byte per pixel.
pub fn path_mask(
    commands: &[PathCommand],
    spec: [i64; 5],
    edges: &mut [[i64; 4]],
    pixels: &mut [u8],
) -> Option<i64> {
    #[cfg(all(inauguration_path, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-path-mask"]
            fn mask(
                commands: *const PathCommand,
                count: usize,
                spec: *const i64,
                edges: *mut [i64; 4],
                room: usize,
                pixels: *mut u8,
                bytes: usize,
            ) -> i64;
        }
        // SAFETY: the two mutable slices are disjoint and the native function
        // checks both capacities before writing. The inputs live through the call.
        return Some(unsafe {
            mask(
                commands.as_ptr(),
                commands.len(),
                spec.as_ptr(),
                edges.as_mut_ptr(),
                edges.len(),
                pixels.as_mut_ptr(),
                pixels.len(),
            )
        });
    }
    #[cfg(not(all(inauguration_path, target_pointer_width = "64")))]
    let _ = (commands, spec, edges, pixels);
    None
}
