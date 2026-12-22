//! cargo test --release -p inuit-abi --test group_stack -- --ignored --nocapture
#![cfg(all(target_arch = "aarch64", target_os = "macos", not(debug_assertions)))]

use inuit_abi::{OK, PaintRequest, inuit_paint, inuit_paint_with_scratch};
use inuit_scene::{DrawRecord, op};

#[test]
#[ignore = "measures the release stack on Apple silicon"]
fn eight_groups_watermark() {
    measure(0);
    measure(64);
}

fn measure(radius: u32) {
    let entry = if radius == 0 {
        inuit_paint as *const ()
    } else {
        inuit_paint_with_scratch as *const ()
    };
    // A full centre tile has 3 × 64 pixels of source on each side.
    const SIDE: usize = 448;
    let viewport = [0., 0., SIDE as f32, SIDE as f32];
    let mut records = [DrawRecord::end(); 17];
    records[..8].fill(DrawRecord {
        op: op::BEGIN,
        border: 0.75,
        ..DrawRecord::fill(viewport, viewport, 1)
    });
    records[0].extra = radius;
    records[8] = DrawRecord::fill(viewport, viewport, 0xff00_00ff);
    let mut pixels = vec![0u8; SIDE * SIDE * 4];
    let request = PaintRequest {
        records: records.as_ptr().cast(),
        records_len: std::mem::size_of_val(&records) as u32,
        pages: std::ptr::null(),
        masks: 0,
        pictures: 0,
        base: std::ptr::null(),
        base_len: 0,
        pixels: pixels.as_mut_ptr(),
        stride: (SIDE * 4) as u32,
        width: SIDE as u32,
        height: SIDE as u32,
    };
    let mut scratch = vec![0u8; 4 * SIDE * (SIDE + 1)];
    let mut painted = 0u32;
    let mut stack = vec![0xa5u8; 512 * 1024];
    let top = stack.as_mut_ptr_range().end.map_addr(|p| p & !15);
    let code: usize;
    // SAFETY: The buffers are live and disjoint. The release C call cannot unwind.
    // x20 preserves SP across the call on the 16-byte-aligned alternate stack.
    // The two-argument entry ignores the scratch pointer and length in x2 and w3.
    unsafe {
        core::arch::asm!(
            "mov x20, sp", "mov sp, x4", "blr x5", "mov sp, x20",
            inlateout("x0") &raw const request => code,
            in("x1") &raw mut painted,
            in("x2") scratch.as_mut_ptr(), in("x3") scratch.len() as u32,
            in("x4") top, in("x5") entry,
            out("x20") _, clobber_abi("C"),
        );
    }
    assert_eq!((code as u32, painted), (OK, 17));
    // All six box passes preserve the uniform centre; only the edges lose ink.
    // Red rounded after each group: 255 → 191 → 143 → 107 → 80 → 60 → 45 → 34 → 26.
    let centre = (SIDE / 2 * SIDE + SIDE / 2) * 4;
    assert_eq!(&pixels[centre..centre + 3], &[0, 0, 26]);
    if radius != 0 {
        assert!((1..26).contains(&pixels[SIDE / 2 * SIDE * 4 + 2]));
    }
    let first = stack.iter().position(|&byte| byte != 0xa5).unwrap();
    assert_ne!(first, 0, "watermark exhausted");
    let depth = top.addr() - stack.as_ptr().addr() - first;
    println!("eight opacity groups, outer blur radius {radius}: {depth} bytes");
}
