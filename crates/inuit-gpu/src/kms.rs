//! Single-CRTC flips after the initial modeset. The Linux host owns the DRM
//! file, framebuffer storage and atomic property list. See docs/design/linux-display.md.

use std::io::{self, ErrorKind};

// include/uapi/drm/{drm_mode.h,drm.h}: atomic flags and drm_event_vblank.
const TEST_ONLY: u32 = 0x0100;
const NONBLOCK: u32 = 0x0200;
const PAGE_FLIP_EVENT: u32 = 1;
const FLIP_COMPLETE: u32 = 2;

/// The caller must retain both the current and queued framebuffers.
pub struct Scanout {
    crtc: u32,
    current: u32,
    pending: Option<(u64, u32)>,
}

impl Scanout {
    /// Start with the framebuffer that the caller has already set on this CRTC.
    pub fn new(crtc: u32, current: u32) -> Self {
        Self {
            crtc,
            current,
            pending: None,
        }
    }

    /// Call `atomic(flags, user_data)` twice on the same request for `next`.
    /// Use a unique cookie per submission on the device file. A failed test
    /// or commit leaves the current buffer on screen and `next` with the caller.
    pub fn submit(
        &mut self,
        next: u32,
        cookie: u64,
        mut atomic: impl FnMut(u32, u64) -> io::Result<()>,
    ) -> io::Result<()> {
        if self.pending.is_some() {
            return Err(ErrorKind::WouldBlock.into());
        }
        if next == 0 || next == self.current {
            return Err(ErrorKind::InvalidInput.into());
        }
        atomic(TEST_ONLY, cookie)?;
        atomic(NONBLOCK | PAGE_FLIP_EVENT, cookie)?;
        self.pending = Some((cookie, next));
        Ok(())
    }

    /// Consume one native-endian DRM event, already split at `drm_event.length`.
    /// Return the retired framebuffer only for our pending flip. Requires
    /// DRM_CAP_CRTC_IN_VBLANK_EVENT so another output cannot retire it.
    pub fn event(&mut self, bytes: &[u8]) -> io::Result<Option<u32>> {
        let invalid = |_| io::Error::from(ErrorKind::InvalidData);
        let word = |i| {
            bytes
                .get(i..i + 4)
                .ok_or(ErrorKind::InvalidData)?
                .try_into()
                .map(u32::from_ne_bytes)
                .map_err(invalid)
        };
        if word(4)? as usize != bytes.len() {
            return Err(ErrorKind::InvalidData.into());
        }
        if word(0)? != FLIP_COMPLETE || word(28)? != self.crtc {
            return Ok(None);
        }
        let cookie = u64::from_ne_bytes(bytes[8..16].try_into().map_err(invalid)?);
        let Some((expected, next)) = self.pending else {
            return Ok(None);
        };
        if expected != cookie {
            return Ok(None);
        }
        self.pending = None;
        Ok(Some(std::mem::replace(&mut self.current, next)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flip(crtc: u32, cookie: u64) -> [u8; 32] {
        let mut bytes = [0; 32];
        bytes[..4].copy_from_slice(&2u32.to_ne_bytes());
        bytes[4..8].copy_from_slice(&32u32.to_ne_bytes());
        bytes[8..16].copy_from_slice(&cookie.to_ne_bytes());
        bytes[28..].copy_from_slice(&crtc.to_ne_bytes());
        bytes
    }

    #[test]
    fn release_only_the_previous_buffer_on_the_matching_flip() {
        let mut output = Scanout::new(42, 10);
        let mut calls = Vec::new();
        let cookie = 1u64 << 40;
        output
            .submit(11, cookie, |flags, id| {
                calls.push((flags, id));
                Ok(())
            })
            .unwrap();
        assert_eq!(calls, [(0x100, cookie), (0x201, cookie)]);
        assert!(output.submit(12, 1, |_, _| panic!()).is_err());
        assert!(output.event(&flip(42, cookie)[..31]).is_err());
        assert_eq!(output.event(&flip(43, cookie)).unwrap(), None);
        assert_eq!(output.event(&flip(42, 0)).unwrap(), None);
        assert_eq!(output.event(&flip(42, cookie)).unwrap(), Some(10));
        assert_eq!(output.event(&flip(42, cookie)).unwrap(), None);
        assert!(output.submit(11, 2, |_, _| panic!()).is_err());
        output.submit(10, 3, |_, _| Ok(())).unwrap();
        assert_eq!(output.event(&flip(42, 3)).unwrap(), Some(11));
    }

    #[test]
    fn failed_requests_never_retire_the_current_buffer() {
        let mut output = Scanout::new(42, 10);
        for fail in [1, 2] {
            let mut calls = 0;
            assert!(
                output
                    .submit(11, 9, |_, _| {
                        calls += 1;
                        if calls == fail {
                            Err(ErrorKind::InvalidInput.into())
                        } else {
                            Ok(())
                        }
                    })
                    .is_err()
            );
            assert_eq!(calls, fail);
            assert_eq!(output.event(&flip(42, 9)).unwrap(), None);
        }
    }
}
