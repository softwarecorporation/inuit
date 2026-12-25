//! Inuit draws the lettering, particle simulation and sequencer into the same surface.
use inuit_scene::DrawRecord;
use inuit_soft::{Target, paint};
use std::cell::RefCell;

const W: usize = 1440;
const H: usize = 720;
const CLIP: [f32; 4] = [0., 0., W as f32, H as f32];

#[derive(Default)]
struct Dot {
    home: [f32; 2],
    offset: [f32; 2],
    velocity: [f32; 2],
    grip: f32,
}

// Construct the word from stems and circular shoulders on a five-pixel lattice.
fn lettering() -> Vec<Dot> {
    let mut dots = Vec::new();
    for x in (0_i32..1100).step_by(5) {
        for y in (0_i32..420).step_by(5) {
            let arch = |x: i32, y: i32| {
                let r = (x - 145).pow(2) + (y - 245).pow(2);
                (0..290).contains(&x)
                    && ((y >= 245 && !(90..200).contains(&x))
                        || (y < 245 && (55 * 55..145 * 145).contains(&r))
                        || (x < 90 && y >= 105))
            };
            let inside = match x {
                0..95 => true,
                155..445 => arch(x - 155, y),
                495..785 => y >= 105 && arch(780 - x, 415 - y + 105),
                840..930 => !(75..105).contains(&y),
                955..1100 => {
                    (990..1070).contains(&x) && y >= 25
                        || (105..180).contains(&y)
                        || (x >= 1070 && y >= 340)
                }
                _ => false,
            };
            if inside {
                dots.push(Dot {
                    home: [(x + 172) as f32, (y + 152) as f32],
                    ..Dot::default()
                });
            }
        }
    }
    dots
}

struct Scene {
    dots: Vec<Dot>,
    records: Vec<DrawRecord>,
    pixels: Vec<u8>,
    cursor: [f32; 2],
    anchor: Option<[f32; 2]>,
    pads: u32,
}

thread_local! {
    static SCENE: RefCell<Scene> = RefCell::new(Scene {
        dots: lettering(), records: Vec::new(), pixels: vec![0; W*H*4],
        cursor: [-1000.;2], anchor: None, pads: 0x11224488,
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn pointer(x: f32, y: f32, down: bool) {
    SCENE.with_borrow_mut(|scene| {
        scene.cursor = [x, y];
        if down && scene.anchor.is_none() {
            scene.anchor = Some([x, y]);
        } else if !down {
            scene.anchor = None;
            for dot in &mut scene.dots {
                dot.grip = 0.;
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn toggle(index: u32) -> u32 {
    SCENE.with_borrow_mut(|scene| {
        if index < 32 {
            scene.pads ^= 1 << index;
        }
        scene.pads
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn notes(step: u32) -> u32 {
    SCENE.with_borrow(|scene| (scene.pads >> (step % 8)) & 0x01010101)
}

fn particles(scene: &mut Scene, blend: f32, time: f32, dt: f32, still: bool, night: bool) {
    let cols = scene.dots.len().div_ceil(58);
    let [mx, my] = scene.cursor;
    for (i, dot) in scene.dots.iter_mut().enumerate() {
        let u = (i / 58) as f32 / cols as f32;
        let v = (i % 58) as f32 / 57.;
        let crest =
            (u * 9. + v * 3. + time).sin() * 108. + (u * 15. - v * 5. - time * 1.4).cos() * 56.;
        let wave = [u * 1440., 380. + (v - 0.5) * 310. + crest];
        let [x, y] = std::array::from_fn(|k| dot.home[k] + (wave[k] - dot.home[k]) * blend);
        let arrival = if still {
            0.
        } else {
            (1. - time * 1.65 + u * 0.92).clamp(0., 1.)
        };
        let y = y + arrival * arrival * 600.;
        let dx = x - mx;
        let dy = y - my;
        let distance = dx.hypot(dy).max(0.1);
        let near = (1. - distance / 168.).max(0.);
        let mut target = [dx, dy].map(|d| d / distance * 90. * near * near);
        if let Some([ax, ay]) = scene.anchor {
            let weight = (1. - (x - ax).hypot(y - ay) / 255.).max(0.);
            dot.grip = dot.grip.max(weight * weight).max(near * near * 0.45);
            let pull = dot.grip.sqrt();
            target = [
                (mx - x) * pull - dy * near * 0.45,
                (my - y) * pull + dx * near * 0.45,
            ];
        }
        // Damped springs preserve momentum on release. Reduced motion tracks input directly.
        for (k, goal) in target.into_iter().enumerate() {
            if still {
                dot.offset[k] = goal;
                dot.velocity[k] = 0.;
            } else {
                dot.velocity[k] += (goal - dot.offset[k]) * dt * 360.;
                dot.velocity[k] *= 1. / (1. + 23. * dt);
                dot.offset[k] += dot.velocity[k] * dt;
            }
        }
        let energy = (near + dot.grip + dot.offset[0].abs() / 200.).min(1.);
        // A halftone crest runs across the lettering before it opens into the tide.
        let depth = (dot.home[1] - 345. - 80. * (u * 8.).sin()) / 180.;
        let letter = 4.6 - 2.3 * (1. - depth.abs()).max(0.).powi(2);
        let d = letter + blend * (2.25 + v * 4. - letter) + energy * 3.;
        let color = match (night, energy > 0.23) {
            (true, true) => 0xffc083ff,
            (true, false) => {
                if v > 0.76 {
                    0xedf7ffff
                } else {
                    0x80cbf0ff
                }
            }
            (false, true) => 0x0689dfff,
            (false, false) => 0x101824ff,
        };
        let mut mark = DrawRecord::fill(
            [x + dot.offset[0] - d / 2., y + dot.offset[1] - d / 2., d, d],
            CLIP,
            color,
        );
        mark.detail = [d / 2.; 4];
        scene.records.push(mark);
    }
}

fn pads(scene: &mut Scene, step: i32) {
    for i in 0..32 {
        let x = (i % 8) as f32 * 180.;
        let y = (i / 8) as f32 * 180.;
        let on = scene.pads & (1 << i) != 0;
        let playing = step == i % 8;
        let color = match (on, playing) {
            (true, true) => 0xffffffff,
            (true, false) => [0xffad80ff, 0xf3d78cff, 0x7adacbff, 0x76aeffff][i as usize / 8],
            (false, true) => 0x394557ff,
            _ => 0x202a39ff,
        };
        let mut pad = DrawRecord::fill([x + 8., y + 8., 164., 164.], CLIP, color);
        pad.detail = [30.; 4];
        scene.records.push(pad);
        let d = if on { 54. } else { 12. };
        let mut note = DrawRecord::fill(
            [x + 90. - d / 2., y + 90. - d / 2., d, d],
            CLIP,
            if on { 0x101824ff } else { 0x667891ff },
        );
        note.detail = [d / 2.; 4];
        scene.records.push(note);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn frame(stage: f32, time: f32, dt: f32, still: bool, step: i32) -> *const u8 {
    SCENE.with_borrow_mut(|scene| {
        scene.records.clear();
        let night = stage >= 0.5;
        if stage >= 1.5 {
            pads(scene, step);
        } else {
            particles(scene, stage.min(1.), time, dt.min(0.04), still, night);
        }
        let paper = if night {
            [0x20, 0x14, 0x0b, 255]
        } else {
            [255; 4]
        };
        for pixel in scene.pixels.chunks_exact_mut(4) {
            pixel.copy_from_slice(&paper);
        }
        paint(
            &scene.records,
            &[],
            &[],
            &mut Target {
                pixels: &mut scene.pixels,
                stride: W * 4,
                width: W as u32,
                height: H as u32,
            },
        );
        // Inuit's BGRX buffer becomes the browser's RGBA frame.
        for pixel in scene.pixels.chunks_exact_mut(4) {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        scene.pixels.as_ptr()
    })
}
