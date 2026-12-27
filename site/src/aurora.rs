//! Fold two curtains of light above a fjord. Each ray is a tinted Inuit mask.
use super::{DrawRecord, MaskPage, NOTE_INK, SCENE, Scene, Target, mark, op, paint, render};

const H: usize = 720;
const SHORE: usize = 536;

pub struct Sky {
    backdrop: Vec<u8>,
    beams: Vec<u8>,
    ridge: Vec<f32>,
    ray: Vec<u8>,
}

fn noise(mut n: u32) -> f32 {
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846ca68b);
    (n ^ (n >> 16)) as f32 / u32::MAX as f32
}

fn tint(from: u32, to: u32, t: f32) -> u32 {
    let t = t.clamp(0., 1.);
    let a = from.to_be_bytes();
    let b = to.to_be_bytes();
    u32::from_be_bytes(std::array::from_fn(|i| {
        (a[i] as f32 * (1. - t) + b[i] as f32 * t) as u8
    }))
}

// The sky, stars and three ridges need painting only when the aspect ratio changes.
// Paint sideways. Each ray runs down one column of the sky, so a whole ray
// becomes a single contiguous row for the software painter to blend.
fn landscape(scene: &mut Scene, width: usize) -> Sky {
    let w = width as f32;
    let clip = [0., 0., SHORE as f32, w];
    let records = &mut scene.records;
    records.clear();
    for y in 0..SHORE {
        let t = y as f32 / SHORE as f32;
        let blue = tint(0x050919ff, 0x245573ff, t * t * t);
        let color = tint(blue, 0xffb196ff, t.powi(10));
        records.push(DrawRecord::fill([y as f32, 0., 1., w], clip, color));
    }
    for i in 0..width as u32 / 2 {
        let x = w * noise(3 * i);
        let y = 468. * noise(3 * i + 1);
        let size = 0.6 + 2.2 * noise(3 * i + 2).powi(6);
        records.push(mark(y, x, size, clip, 0xd8eaffb0));
    }
    let mut ridge = vec![SHORE as f32; width];
    for (layer, color) in [0x395579ff, 0x1a3450ff, 0x090f1eff].into_iter().enumerate() {
        let mut previous = 0.;
        for (x, limit) in ridge.iter_mut().enumerate() {
            let u = x as f32 / w;
            let peak = |centre: f32, spread: f32| (1. - (u - centre).abs() / spread).max(0.);
            let elevation = match layer {
                0 => 30. + 55. * peak(0.38, 0.21) + 38. * peak(0.71, 0.13),
                1 => 10. + 105. * peak(0.23, 0.27) + 122. * peak(0.91, 0.28),
                _ => 105. * peak(0., 0.35) + 66. * peak(1., 0.27),
            };
            let mut height = elevation;
            for octave in [24., 57., 134., 330., 756.] {
                let pos = octave * (u + layer as f32 * 1.43);
                let i = pos as u32;
                let value = noise(i) + (noise(i + 1) - noise(i)) * pos.fract();
                height += (value - 0.5) * 820. / octave;
            }
            let top = (SHORE as f32 - height).round();
            *limit = limit.min(top);
            let shade = tint(color, 0x91accfff, (top - previous) * 0.08);
            previous = top;
            let rect = [top, x as f32, height.ceil() + 1., 1.];
            records.push(DrawRecord::fill(rect, clip, color));
            if layer != 2 && height > 36. && shade != color {
                let snow = (height - 36.) * (0.23 + noise(x as u32) * 0.26);
                records.push(DrawRecord::fill([top, x as f32, snow, 1.], clip, shade));
            }
        }
    }
    render(scene, SHORE, width, [0x19, 0x0e, 0x09, 255]);
    // The luminous hem has a short falloff below and a long tail above.
    let ray = (0..512)
        .map(|y| {
            let d = y as f32 - 432.;
            let glow = (1. - d.abs() / if d < 0. { 432. } else { 80. }).powi(3);
            let edge = (1. - d.abs() / 28.).max(0.).powi(2);
            (195. * glow + 60. * edge) as u8
        })
        .collect();
    Sky {
        backdrop: scene.pixels.clone(),
        beams: Vec::new(),
        ridge,
        ray,
    }
}

// Project a pleated ribbon. One segment can run back over the preceding one.
// Fill the space between samples so every screen column receives a ray.
const FOLDS: [[f32; 2]; 12] = [
    [-0.3, 0.41],
    [-0.12, 0.48],
    [0.14, 0.58],
    [0.38, 0.56],
    [0.59, 0.37],
    [0.49, 0.33],
    [0.56, 0.19],
    [0.74, 0.39],
    [0.87, 0.44],
    [0.82, 0.33],
    [1.14, 0.09],
    [1.3, 0.14],
];

fn bell(d: f32) -> f32 {
    (1. - d * d).max(0.).powi(2)
}

#[unsafe(no_mangle)]
pub extern "C" fn aurora(
    width: usize,
    time: f32,
    reveal: f32,
    beat: f32,
    pointer_x: f32,
    pointer_y: f32,
    pull: f32,
) -> *const u8 {
    SCENE.with_borrow_mut(|scene| {
        if scene
            .sky
            .as_ref()
            .is_none_or(|sky| sky.ridge.len() != width)
        {
            scene.sky = Some(landscape(scene, width));
        }
        let sky = scene.sky.as_mut().unwrap();
        let w = width as f32;
        let portrait = (2. - w / H as f32).clamp(0., 1.);
        let mut chords = [(0., 0., 0); 8];
        for (i, (tone, pulse, color)) in chords.iter_mut().enumerate() {
            let mut count = 0.;
            for (row, pitch) in [1., 0.6, -0.4, -0.8].into_iter().enumerate() {
                if scene.pads & (1 << (8 * row + i)) != 0 {
                    *tone += pitch;
                    count += 1.;
                    *color = tint(*color, NOTE_INK[row], 1. / count);
                }
            }
            if count > 0. && beat >= 0. {
                // Peak just after the attack, then decay into the next note.
                let age = (beat + 8. - i as f32) % 8.;
                *pulse = bell((age - 0.2) / if age < 0.2 { 0.2 } else { 1.35 });
            }
        }
        sky.beams.clone_from(&sky.backdrop);
        scene.records.clear();
        for far in [true, false] {
            let mut last = (-1., 0.);
            for (i, knots) in FOLDS.windows(4).enumerate() {
                for k in 0..32 {
                    let t = k as f32 / 32.;
                    let spline = |axis: usize| {
                        let [a, b, c, d] = [0, 1, 2, 3].map(|j| knots[j][axis]);
                        b + 0.5
                            * t
                            * ((c - a)
                                + t * ((2. * a - 5. * b + 4. * c - d) + t * (3. * (b - c) + d - a)))
                    };
                    let phase = i as f32 + t;
                    let drift = (phase * 2.1 + time * 0.41).sin();
                    let mut u = spline(0) + drift * 0.022;
                    let mut v = spline(1) + (phase * 3.5 - time * 0.76).sin() * 0.025;
                    if far {
                        u += 0.08 * (phase * 1.9 - time * 0.3).cos();
                        v = 0.17 + v * 0.86 + 0.07 * drift;
                    }
                    let mut ink = if far {
                        tint(0x3968ff80, 0x9673ffb0, drift)
                    } else {
                        tint(0x19dbd0c0, 0xc2ffaafe, 0.46 + drift * 0.38)
                    };
                    let mut light = 0.;
                    for (key, &(pitch, hit, color)) in chords.iter().enumerate() {
                        let weight = bell((u * 8. - key as f32 - 0.5) / 1.4);
                        v -= weight * pitch * (0.027 + 0.13 * hit);
                        light += weight * hit;
                        if weight * hit > 0. {
                            ink = tint(ink, color, weight * hit);
                        }
                    }
                    v += portrait * (0.65 - v) * 0.48;
                    let grip = pull * bell((u - pointer_x) / 0.26);
                    v += grip * (pointer_y - v).clamp(-0.24, 0.24);
                    let (prior, base) = last;
                    last = (u, v);
                    // A fold turns edge-on before it doubles back. Feather the seam.
                    let face = 1. - bell((u - prior) * 32. / 0.105);
                    let col = (u * w).round() as i32;
                    let prev = (prior * w).round() as i32;
                    for x in col.min(prev).max(0)..col.max(prev).min(width as i32) {
                        let y = base + (v - base) * (x - prev) as f32 / (col - prev) as f32;
                        let streak = (x as f32 * 0.13 + time + 3. * drift).sin();
                        let grain = noise(x as u32);
                        let gain = 0.72 + 0.13 * streak + 0.23 * grain + light * 0.4 + grip * 0.5;
                        let ramp = (reveal * 1.4 - x as f32 / w).clamp(0., 0.4) * 2.5;
                        let alpha = ((ink & 255) as f32 * gain * ramp * face).min(255.) as u32;
                        if alpha == 0 {
                            continue;
                        }
                        let top = (y * H as f32).round() - 432.;
                        scene.records.push(DrawRecord {
                            op: op::BLIT,
                            color: (ink & !255) | alpha,
                            rect: [top, x as f32, 512., 1.],
                            clip: [0., 0., sky.ridge[x as usize], w],
                            detail: [0., 0., 512., 1.],
                            extra: 0,
                            border: 0.,
                        });
                    }
                }
            }
        }
        paint(
            &scene.records,
            &[MaskPage {
                width: 512,
                height: 1,
                pixels: &sky.ray,
            }],
            &[],
            &mut Target {
                pixels: &mut sky.beams,
                width: SHORE as u32,
                height: width as u32,
                stride: SHORE * 4,
            },
        );
        // Return to screen coordinates while converting Inuit's BGRX to RGBA.
        scene.pixels.resize(width * H * 4, 0);
        let (land, sea) = scene
            .pixels
            .as_chunks_mut::<4>()
            .0
            .split_at_mut(SHORE * width);
        let columns = sky.beams.as_chunks::<4>().0;
        for (y, row) in land.chunks_exact_mut(width).enumerate() {
            for (x, pixel) in row.iter_mut().enumerate() {
                let [b, g, r, _] = columns[x * SHORE + y];
                *pixel = [r, g, b, 255];
            }
        }
        // Reflect the painted sky and peaks in short, displaced horizontal strips.
        for (i, row) in sea.chunks_exact_mut(width).enumerate() {
            let depth = i as f32 / (H - SHORE) as f32;
            let wind = (i as f32 * 1.7 + time * 2.1).sin() + noise(i as u32) * 2. - 1.;
            let y = (SHORE - 1).saturating_sub((depth * (400. + wind * 26.)) as usize);
            let offset = (wind * (2. + depth * 16.)).round() as i32;
            let opacity = ((0.7 + wind * 0.14) * (1. - depth) * 256.) as u32;
            for (x, pixel) in row.iter_mut().enumerate() {
                let src = land[y * width + (x as i32 + offset).clamp(0, width as i32 - 1) as usize];
                *pixel = [9, 14, 25, 255];
                for c in 0..3 {
                    pixel[c] =
                        ((src[c] as u32 * opacity + pixel[c] as u32 * (256 - opacity)) >> 8) as u8;
                }
            }
        }
        scene.pixels.as_ptr()
    })
}
