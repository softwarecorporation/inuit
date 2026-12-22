//! cargo test --release -p inuit-abi --test group_stack -- --ignored --nocapture
#![cfg(all(target_arch = "aarch64", target_os = "macos", not(debug_assertions)))]

use inuit_abi::{OK, PaintRequest, inuit_paint};
use inuit_scene::{DrawRecord, op};

#[test]
#[ignore = "measures the release stack on Apple silicon"]
fn eight_opacity_groups_watermark() {
    let viewport = [0., 0., 64., 64.];
    let mut records = [DrawRecord::end(); 17];
    records[..8].fill(DrawRecord {
        op: op::BEGIN,
        border: 0.75,
        ..DrawRecord::fill(viewport, viewport, 1)
    });
    records[8] = DrawRecord::fill(viewport, viewport, 0xff00_00ff);
    let mut pixels = vec![0u8; 64 * 64 * 4];
    let request = PaintRequest {
        records: records.as_ptr().cast(),
        records_len: std::mem::size_of_val(&records) as u32,
        pages: std::ptr::null(),
        masks: 0,
        pictures: 0,
        base: std::ptr::null(),
        base_len: 0,
        pixels: pixels.as_mut_ptr(),
        stride: 64 * 4,
        width: 64,
        height: 64,
    };
    let mut painted = 0u32;
    let mut stack = vec![0xa5u8; 512 * 1024];
    let top = stack.as_mut_ptr_range().end.map_addr(|p| p & !15);
    let code: usize;
    // SAFETY: The buffers are live and disjoint. The release C call cannot unwind.
    // x20 preserves SP across the call on the 16-byte-aligned alternate stack.
    unsafe {
        core::arch::asm!(
            "mov x20, sp", "mov sp, x2", "bl {paint}", "mov sp, x20",
            paint = sym inuit_paint,
            inlateout("x0") &raw const request => code,
            in("x1") &raw mut painted, in("x2") top,
            out("x20") _, clobber_abi("C"),
        );
    }
    assert_eq!((code as u32, painted), (OK, 17));
    // Red rounded after each group: 255 → 191 → 143 → 107 → 80 → 60 → 45 → 34 → 26.
    assert_eq!(&pixels[(32 * 64 + 32) * 4..][..3], &[0, 0, 26]);
    let first = stack.iter().position(|&byte| byte != 0xa5).unwrap();
    assert_ne!(first, 0, "watermark exhausted");
    let depth = top.addr() - stack.as_ptr().addr() - first;
    println!("inuit_paint with eight opacity groups: {depth} bytes");
}
