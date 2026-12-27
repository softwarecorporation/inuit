//! Website-only comparison. No reference renderer is linked into Inuit.
use std::cell::RefCell;

// Adapted from anomalyco/rune 2e1b499, crates/rune-cpu-boot/src/shade.rs,
// sd_rounded. Copyright (c) 2026 Anomaly, MIT (public/benchmarks/rune.txt).
// The drawing only uses nonnegative radii, so it never needs sd_continuous.
fn rune(p: [f32; 2], half: [f32; 2], radii: [f32; 4]) -> f32 {
    let r = if p[0] > 0.0 {
        if p[1] > 0.0 { radii[2] } else { radii[1] }
    } else if p[1] > 0.0 {
        radii[3]
    } else {
        radii[0]
    };
    let r = r.min(half[0].min(half[1]));
    let q = [p[0].abs() - half[0] + r, p[1].abs() - half[1] + r];
    let (a, b) = (q[0].max(0.0), q[1].max(0.0));
    q[0].max(q[1]).min(0.0) + (a * a + b * b).sqrt() - r
}

// GPUI 0.2.2, src/platform/mac/shaders.metal. Copyright 2022–2025 Zed
// Industries, Inc., Apache-2.0 (public/benchmarks/gpui.txt). Scalar Rust port
// of pick_corner_radius and quad_sdf_impl for a quad centred at the origin.
fn gpui([x, y]: [f32; 2], half: [f32; 2], radii: [f32; 4]) -> f32 {
    let r = if x < 0.0 {
        if y < 0.0 { radii[0] } else { radii[3] }
    } else if y < 0.0 {
        radii[1]
    } else {
        radii[2]
    };
    let (a, b) = (x.abs() - half[0] + r, y.abs() - half[1] + r);
    if r == 0.0 {
        return a.max(b);
    }
    let (u, v) = (a.max(0.0), b.max(0.0));
    (u * u + v * v).sqrt() + a.max(b).min(0.0) - r
}

const SIDE: usize = 256;

thread_local! {
    static FRAME: RefCell<Vec<u32>> = RefCell::new(vec![0; SIDE * SIDE]);
}

fn draw(
    frame: &mut [u32],
    radius: f32,
    twist: f32,
    distance: impl Fn([f32; 2], [f32; 2], [f32; 4]) -> f32,
) {
    frame.fill(u32::MAX);
    for layer in 0..16 {
        let t = layer as f32 / 15.;
        let half = 88. - 75. * t;
        let r = half * radius;
        let radii = [r, r * 0.32, r, r * 0.32];
        let (sin, cos) = (twist * t - 0.35).sin_cos();
        let extent = (half * std::f32::consts::SQRT_2 + 2.).ceil() as usize;
        let start = SIDE / 2 - extent;
        let end = SIDE / 2 + extent;
        for row in start..end {
            let y = row as f32 + 0.5 - SIDE as f32 / 2.;
            for col in start..end {
                let x = col as f32 + 0.5 - SIDE as f32 / 2.;
                let p = [x * cos - y * sin, x * sin + y * cos];
                let d = distance(p, [half; 2], radii).abs();
                let paper = ((d - 0.48).clamp(0., 1.) * 239.) as u32 + 16;
                let pixel = &mut frame[row * SIDE + col];
                *pixel = (*pixel).min(0xff000000 | (paper * 0x010101));
            }
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn paint(renderer: u32, radius: f32, twist: f32) -> *const u32 {
    FRAME.with_borrow_mut(|pixels| {
        match renderer {
            0 => draw(pixels, radius, twist, |[x, y], [w, h], radii| {
                inuit_soft::distance(x, y, [-w, -h, w * 2., h * 2.], radii)
            }),
            1 => draw(pixels, radius, twist, rune),
            2 => draw(pixels, radius, twist, gpui),
            _ => return std::ptr::null(),
        }
        pixels.as_ptr()
    })
}
