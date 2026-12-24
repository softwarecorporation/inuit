//! Borrowed command stream for `inaug/scene/path.in`. Coordinates are signed
//! quarter pixels; the first word names the verb, followed by up to three pairs.

#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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

    /// Convert quarter points to the nearest quarter device pixel, rounding
    /// ties away from zero. The scale must be positive and finite, and each
    /// rounded coordinate must fit the rasterizer's ±4096 pixel range.
    pub fn scaled(mut self, scale: f32) -> Result<Self, PathReadError> {
        #[cfg(all(inauguration_path, target_pointer_width = "64"))]
        if crate::asked() != 1 {
            unsafe extern "C" {
                #[link_name = "inuit-path-scale"]
                fn scale_command(cmd: *mut PathCommand, bits: u64) -> i64;
            }
            // SAFETY: the call borrows only the six coordinates of this local copy.
            let ok = unsafe { scale_command(&mut self, f64::from(scale).to_bits()) };
            return (ok == 1).then_some(self).ok_or(PathReadError::Invalid);
        }
        if !scale.is_finite() || scale <= 0.0 {
            return Err(PathReadError::Invalid);
        }
        for coordinate in &mut self.0[1..] {
            // Keep the product exact for reader coordinates until rounding.
            let value = *coordinate as f64 * f64::from(scale);
            *coordinate = (value + if value < 0.0 { -0.5 } else { 0.5 }) as i64;
            if !(-16384..=16384).contains(coordinate) {
                return Err(PathReadError::Invalid);
            }
        }
        Ok(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathReadError {
    Invalid,
    CommandsFull,
    WorkLimit,
}

/// Read bare absolute M/L/Q/C/Z commands, without a source prefix. Separate
/// verbs and whole coordinates (−4096 through 4096) with spaces, tabs, CR or
/// LF. Start each contour with M. Only a new M may follow Z.
///
/// Returns the length of the command prefix in `out`, in quarter points.
/// On error the output is scratch. Limit: 131072 bytes and 4096 commands.
pub fn path_read(text: &[u8], out: &mut [PathCommand]) -> Result<usize, PathReadError> {
    use PathReadError::*;
    #[cfg(all(inauguration_path, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-path-read"]
            fn read(text: *const u8, len: usize, out: *mut PathCommand, room: usize) -> i64;
        }
        // SAFETY: the reader bounds each byte load and checks room before
        // writing a seven-word command. Neither slice escapes the call.
        let result = unsafe { read(text.as_ptr(), text.len(), out.as_mut_ptr(), out.len()) };
        return match result {
            -2 => Err(CommandsFull),
            -3 => Err(WorkLimit),
            n if n > 0 => Ok(n as usize),
            _ => Err(Invalid),
        };
    }

    if text.len() > 131072 {
        return Err(WorkLimit);
    }
    let mut tokens = text
        .split(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r'))
        .filter(|token| !token.is_empty());
    let mut count = 0;
    let mut active = false;
    while let Some(verb) = tokens.next() {
        let (kind, pairs) = match verb {
            b"M" => (0, 1),
            b"L" if active => (1, 1),
            b"Q" if active => (2, 2),
            b"C" if active => (3, 3),
            b"Z" if active => (4, 0),
            _ => return Err(Invalid),
        };
        if count == 4096 {
            return Err(WorkLimit);
        }
        let slot = out.get_mut(count).ok_or(CommandsFull)?;
        let mut words = [0; 7];
        words[0] = kind;
        for word in words.iter_mut().skip(1).take(2 * pairs) {
            let token = tokens.next().ok_or(Invalid)?;
            if token.starts_with(b"+") {
                return Err(Invalid);
            }
            let value = core::str::from_utf8(token)
                .ok()
                .and_then(|s| s.parse::<i64>().ok())
                .filter(|v| (-4096..=4096).contains(v))
                .ok_or(Invalid)?;
            *word = value * 4;
        }
        *slot = PathCommand(words);
        active = kind != 4;
        count += 1;
    }
    if count == 0 { Err(Invalid) } else { Ok(count) }
}

/// Radius in quarter device pixels, or zero for an unusable stroke width.
pub fn path_radius(width: f32, scale: f32) -> Option<u16> {
    #[cfg(all(inauguration_path, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-path-radius"]
            fn radius(width: u64, scale: u64) -> i64;
        }
        // SAFETY: only scalar values cross the call.
        return Some(unsafe { radius(width.to_bits().into(), scale.to_bits().into()) } as u16);
    }
    #[cfg(not(all(inauguration_path, target_pointer_width = "64")))]
    let _ = (width, scale);
    None
}

/// One dimension of a path mask, in whole device pixels.
pub fn path_extent(length: f32) -> Option<i32> {
    #[cfg(all(inauguration_path, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-path-extent"]
            fn extent(bits: u64) -> i64;
        }
        // SAFETY: only the bits of a single float cross the call.
        return Some(unsafe { extent(length.to_bits().into()) } as i32);
    }
    #[cfg(not(all(inauguration_path, target_pointer_width = "64")))]
    let _ = length;
    None
}

/// Upper bound on the edges needed to flatten a path image.
pub fn path_edge_room(commands: &[PathCommand]) -> Option<usize> {
    #[cfg(all(inauguration_path, target_pointer_width = "64"))]
    if crate::asked() != 1 {
        unsafe extern "C" {
            #[link_name = "inuit-path-edge-room"]
            fn room(commands: *const PathCommand, count: usize) -> usize;
        }
        // SAFETY: reads only the first word of each seven-word command.
        return Some(unsafe { room(commands.as_ptr(), commands.len()) });
    }
    #[cfg(not(all(inauguration_path, target_pointer_width = "64")))]
    let _ = commands;
    None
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
