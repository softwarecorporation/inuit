//! Inuit draws the snow, lettering and sequencer. The browser presents the pixels.
use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint};
use inuit_text::MaskPage;
use std::cell::RefCell;

mod snow;

const W: usize = 1440;
const H: usize = 720;
const CLIP: [f32; 4] = [0., 0., W as f32, H as f32];

#[derive(Default)]
struct Dot {
    home: [f32; 2],
    diameter: f32,
    depth: f32,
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
    masks: Vec<u8>,
    cursor: [f32; 2],
    anchor: Option<[f32; 2]>,
    pads: u32,
}

thread_local! {
    static SCENE: RefCell<Scene> = const { RefCell::new(Scene {
        dots: Vec::new(), records: Vec::new(), pixels: Vec::new(), masks: Vec::new(),
        cursor: [-1000.;2], anchor: None, pads: 0x11224488,
    }) };
}

#[unsafe(no_mangle)]
pub extern "C" fn pointer(x: f32, y: f32, down: bool) {
    SCENE.with_borrow_mut(|scene| {
        scene.cursor = [x, y];
        if down && scene.anchor.is_none() {
            scene.anchor = Some([x, y]);
        } else if !down && scene.anchor.take().is_some() {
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

impl Dot {
    fn displace(
        &mut self,
        [x, y]: [f32; 2],
        [mx, my]: [f32; 2],
        anchor: Option<[f32; 2]>,
        dt: f32,
        still: bool,
    ) -> (f32, f32, f32) {
        let dx = x - mx;
        let dy = y - my;
        let distance = dx.hypot(dy).max(0.1);
        let near = (1. - distance / 168.).max(0.);
        let mut target = [dx, dy].map(|d| d / distance * 90. * near * near);
        if let Some([ax, ay]) = anchor {
            let weight = (1. - (x - ax).hypot(y - ay) / 255.).max(0.);
            self.grip = self.grip.max(weight * weight).max(near * near * 0.45);
            let pull = self.grip.sqrt();
            target = [
                (mx - x) * pull - dy * near * 0.45,
                (my - y) * pull + dx * near * 0.45,
            ];
        }
        // Damped springs preserve momentum on release. Reduced motion tracks input directly.
        for (k, goal) in target.into_iter().enumerate() {
            if still {
                self.offset[k] = goal;
                self.velocity[k] = 0.;
            } else {
                self.velocity[k] += (goal - self.offset[k]) * dt * 360.;
                self.velocity[k] *= 1. / (1. + 23. * dt);
                self.offset[k] += self.velocity[k] * dt;
            }
        }
        let energy = (near + self.grip + self.offset[0].abs() / 200.).min(1.);
        (x + self.offset[0], y + self.offset[1], energy)
    }
}

fn particles(scene: &mut Scene, blend: f32, time: f32, dt: f32, still: bool, night: bool) {
    let cols = scene.dots.len().div_ceil(58);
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
        let (x, y, energy) = dot.displace([x, y], scene.cursor, scene.anchor, dt, still);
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
        scene.records.push(mark(x, y, d, CLIP, color));
    }
}

// Cache circles as glyphs. Each row has one diameter at 4 × 4 subpixel origins.
const MASK_WIDTH: usize = 16 * 16;
const SIZES: usize = 201;

fn circles() -> Vec<u8> {
    let mut masks = vec![0; MASK_WIDTH * 16 * SIZES];
    for origin in 0..16 {
        for y in 0..16 {
            for x in 0..16 {
                let dx = x as f32 - 7.5 - (origin % 4) as f32 / 4.;
                let dy = y as f32 - 7.5 - (origin / 4) as f32 / 4.;
                let distance = dx.hypot(dy);
                for size in 0..SIZES {
                    let at = (size * 16 + y) * MASK_WIDTH + origin * 16 + x;
                    masks[at] = inuit_soft::coverage(distance - size as f32 / 32.) as u8;
                }
            }
        }
    }
    masks
}

fn mark(x: f32, y: f32, d: f32, clip: [f32; 4], color: u32) -> DrawRecord {
    let (x, y) = ((x * 4.).round() as i32, (y * 4.).round() as i32);
    let origin = (y & 3) * 4 + (x & 3);
    let size = (d * 16.).round().min((SIZES - 1) as f32);
    let half = (size / 32.).ceil() + 1.;
    let side = half * 2.;
    DrawRecord {
        op: op::BLIT,
        rect: [(x >> 2) as f32 - half, (y >> 2) as f32 - half, side, side],
        detail: [
            origin as f32 * 16. + 8. - half,
            size * 16. + 8. - half,
            side,
            side,
        ],
        color,
        clip,
        border: 0.,
        extra: 0,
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
            if scene.dots.is_empty() {
                scene.dots = lettering();
            }
            particles(scene, stage.min(1.), time, dt.min(0.04), still, night);
        }
        let paper = if night {
            [0x20, 0x14, 0x0b, 255]
        } else {
            [255; 4]
        };
        render(scene, W, H, paper);
        // Inuit's BGRX buffer becomes the browser's RGBA frame.
        for pixel in scene.pixels.as_chunks_mut::<4>().0 {
            pixel.swap(0, 2);
            pixel[3] = 255;
        }
        scene.pixels.as_ptr()
    })
}

fn render(scene: &mut Scene, width: usize, height: usize, paper: [u8; 4]) {
    if scene.masks.is_empty() {
        scene.masks = circles();
    }
    scene.pixels.resize(width * height * 4, 0);
    scene.pixels.as_chunks_mut::<4>().0.fill(paper);
    paint(
        &scene.records,
        &[MaskPage {
            width: MASK_WIDTH as u32,
            height: (16 * SIZES) as u32,
            pixels: &scene.masks,
        }],
        &[],
        &mut Target {
            pixels: &mut scene.pixels,
            stride: width * 4,
            width: width as u32,
            height: height as u32,
        },
    );
}
