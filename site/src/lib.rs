//! The browser passes input and displays the buffer. Inuit paints every point.
use inuit_scene::DrawRecord;
use inuit_soft::{Target, paint};
use std::{cell::RefCell, f32::consts::TAU};

const SIZE: usize = 960;
const CLIP: [f32; 4] = [0., 0., SIZE as f32, SIZE as f32];
const ROWS: usize = 44;
const COLS: usize = 168;

struct Field {
    pixels: Vec<u8>,
    dots: Vec<DrawRecord>,
    twist: f32,
    height: f32,
    turn: f32,
}

thread_local! {
    static FIELD: RefCell<Field> = RefCell::new(Field {
        pixels: vec![0; SIZE * SIZE * 4],
        dots: Vec::with_capacity(ROWS * COLS),
        twist: 3., height: 1., turn: 0.,
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn rotate(delta: f32) {
    FIELD.with_borrow_mut(|s| s.turn = (s.turn + delta) % TAU);
}

#[unsafe(no_mangle)]
pub extern "C" fn shape(twist: f32, height: f32) {
    FIELD.with_borrow_mut(|s| {
        s.twist = twist.clamp(1., 7.);
        s.height = height.clamp(0., 1.6);
    });
}

// Shared coordinates keep each particle on its own continuous path between scenes.
fn point(mode: usize, u: f32, v: f32, t: f32, field: &Field) -> [f32; 3] {
    let a = TAU * u;
    let b = TAU * v;
    match mode {
        0 => {
            let phase = a * 3. + t;
            let r = 257. + 78. * phase.cos() + 84. * b.cos();
            [r * a.cos(), r * a.sin(), 126. * phase.sin() + 84. * b.sin()]
        }
        1 => {
            let x = u * 2. - 1.;
            let z = v * 2. - 1.;
            let wave = (a * 1.5 + t * 2. + b).sin() + (a - b * 0.8 - t).cos();
            [x * 377., wave * 75. * field.height, z * 245.]
        }
        2 => {
            let phase = a * field.twist + t;
            let r = 152. + 48. * b.cos();
            [
                r * phase.cos(),
                (u - 0.5) * 740.,
                r * phase.sin() + 48. * b.sin(),
            ]
        }
        3 => {
            let (s, c) = (v * 3.08 + 0.03).sin_cos();
            let radius = 320. + 22. * (5. * a + b * 4. + t).sin();
            [radius * s * a.cos(), radius * c, radius * s * a.sin()]
        }
        _ => {
            let r = 80. + v * 318.;
            [r * a.cos(), r * a.sin(), 75. * (a * 5. - b + t).cos()]
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn frame(stage: f32, time: f32, reveal: f32, dark: bool) -> *const u8 {
    FIELD.with_borrow_mut(|field| {
        let stage = stage.clamp(0., 4.);
        let mode = stage as usize;
        let blend = stage.fract();
        let (yaw, front) = (field.turn + time * 0.18 + stage * 0.65).sin_cos();
        let (pitch, up) = (0.64 + 0.18 * time.sin()).sin_cos();
        let (tilt, right) = (-0.44 + stage * 0.12).sin_cos();
        field.dots.clear();
        for col in 0..COLS {
            let u = col as f32 / COLS as f32;
            if u > reveal {
                break;
            }
            for row in 0..ROWS {
                let v = row as f32 / ROWS as f32;
                let mut p = point(mode, u, v, time, field);
                if blend > 0. {
                    let next = point(mode + 1, u, v, time, field);
                    for (value, end) in p.iter_mut().zip(next) {
                        *value += (end - *value) * blend;
                    }
                }
                let [x, y, z] = p;
                let (x, z) = (front * x + yaw * z, front * z - yaw * x);
                let (y, z) = (up * y - pitch * z, pitch * y + up * z);
                let depth = (0.5 + z / 900.).clamp(0., 1.);
                let d = 2.8 + 4.6 * depth * depth;
                let (x, y) = (
                    480. + right * x - tilt * y - d / 2.,
                    480. + tilt * x + right * y - d / 2.,
                );
                let ink = match (dark, row) {
                    (true, 0..=5) => 0xebcb8b00,
                    (true, _) => 0x88c0d000,
                    (false, 0..=5) => 0x087b9d00,
                    (false, _) => 0x16294700,
                };
                let mut dot =
                    DrawRecord::fill([x, y, d, d], CLIP, ink | (135. + 120. * depth) as u32);
                dot.detail = [d / 2.; 4];
                field.dots.push(dot);
            }
        }
        // BGRX is Inuit's native output. The browser accepts RGBA.
        let paper = if dark {
            [0x40, 0x34, 0x2e, 255]
        } else {
            [255; 4]
        };
        for pixel in field.pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&paper);
        }
        paint(
            &field.dots,
            &[],
            &[],
            &mut Target {
                pixels: &mut field.pixels,
                stride: SIZE * 4,
                width: SIZE as u32,
                height: SIZE as u32,
            },
        );
        for pixel in field.pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        field.pixels.as_ptr()
    })
}
