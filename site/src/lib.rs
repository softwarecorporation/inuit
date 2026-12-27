//! Inuit draws the snow, lettering, aurora and score. The browser presents the pixels.
use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint};
use inuit_text::MaskPage;
use std::cell::RefCell;

mod aurora;
mod snow;
mod surface;
use surface::Surface;

const W: usize = 1440;
const NOTE_INK: [u32; 4] = [0xffcf94ff, 0xb9faa3ff, 0x5ce2cfff, 0x80aaffff];

#[derive(Default)]
struct Dot {
    home: [f32; 2],
    letter: [f32; 2],
    diameter: f32,
    depth: f32,
    offset: [f32; 2],
    velocity: [f32; 2],
    grip: Option<[f32; 2]>,
}

// Construct the word from stems and circular shoulders on a five-pixel lattice.
fn lettering() -> Vec<[f32; 2]> {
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
                dots.push([(x + 172) as f32, (y + 152) as f32]);
            }
        }
    }
    dots
}

struct Scene {
    dots: Vec<Dot>,
    net: Vec<Dot>,
    surface: Surface,
    records: Vec<DrawRecord>,
    pixels: Vec<u8>,
    masks: Vec<u8>,
    cursor: [f32; 2],
    anchor: Option<[f32; 2]>,
    pads: u32,
    sky: Option<aurora::Sky>,
}

thread_local! {
    static SCENE: RefCell<Scene> = const { RefCell::new(Scene {
        dots: Vec::new(), net: Vec::new(), surface: Surface::POSTER,
        records: Vec::new(), pixels: Vec::new(), masks: Vec::new(),
        cursor: [-1000.;2], anchor: None, pads: 0x11224488, sky: None,
    }) };
}

#[unsafe(no_mangle)]
pub extern "C" fn pointer(x: f32, y: f32, down: bool) {
    SCENE.with_borrow_mut(|scene| {
        scene.cursor = [x, y];
        if down && scene.anchor.is_none() {
            scene.anchor = Some([x, y]);
        } else if !down && scene.anchor.take().is_some() {
            for dot in scene.dots.iter_mut().chain(&mut scene.net) {
                dot.grip = None;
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
        radius: f32,
        dt: f32,
        still: bool,
    ) -> (f32, f32, f32) {
        let dx = x - mx;
        let dy = y - my;
        // Foreshorten the sheet towards the pointer. Even at rest the centre is filled.
        let r2 = (dx * dx + dy * dy) / (radius * radius);
        let lift = (1. - r2).max(0.).powi(3);
        let mut target = [-dx * 0.22 * lift, -(dy * 0.34 + radius * 0.075) * lift];
        let mut tension = lift;
        if let Some([ax, ay]) = anchor {
            // Remember the patch we picked up, not the points we pass over. The inner
            // patch travels intact; the rest of the cloth stretches away from it.
            let [gx, gy] = *self.grip.get_or_insert([x - ax, y - ay]);
            let edge = ((gx.hypot(gy) / radius - 0.23) / 1.35).clamp(0., 1.);
            let pull = 1. - edge * edge * (3. - 2. * edge);
            target[0] += (gx * 0.93 - dx - target[0]) * pull;
            target[1] += (gy * 0.84 - dy - target[1]) * pull;
            tension = tension.max(pull);
        }
        if still {
            self.offset = target;
            self.velocity = [0.; 2];
        } else {
            // Catch up on slow frames without taking a single unstable spring step.
            // After a long idle period, limit the work to eight steps.
            let mut ticks = (dt * 60.).min(8.);
            while ticks > 0. {
                let step = ticks.min(1.) / 60.;
                for (k, goal) in target.into_iter().enumerate() {
                    self.velocity[k] += (goal - self.offset[k]) * step * 360.;
                    self.velocity[k] *= 1. / (1. + 23. * step);
                    self.offset[k] += self.velocity[k] * step;
                }
                ticks -= 1.;
            }
        }
        let energy = tension.max(((self.offset[0].abs() + self.offset[1].abs()) / radius).min(1.));
        (x + self.offset[0], y + self.offset[1], energy)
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

#[unsafe(no_mangle)]
pub extern "C" fn sequencer(step: i32) -> *const u8 {
    const H: usize = 320;
    const CLIP: [f32; 4] = [0., 0., W as f32, H as f32];
    SCENE.with_borrow_mut(|scene| {
        scene.records.clear();
        for i in 0..32 {
            let x = (i % 8) as f32 * 180.;
            let y = (i / 8) as f32 * 80. + 40.;
            let on = scene.pads & (1 << i) != 0;
            let playing = step == i % 8;
            let color = match (on, playing) {
                (true, true) => 0xffffffff,
                (true, false) => NOTE_INK[i as usize / 8],
                (false, true) => 0xb4c6daff,
                _ => 0x516072ff,
            };
            let h = if on {
                if playing { 28. } else { 18. }
            } else {
                3.
            };
            let mut note = DrawRecord::fill([x + 8., y - h / 2., 164., h], CLIP, color);
            note.detail = [h / 2.; 4];
            scene.records.push(note);
        }
        render(scene, W, H, [0x19, 0x0e, 0x09, 255]);
        rgba(&mut scene.pixels)
    })
}

// Inuit's BGRX buffer becomes the browser's RGBA frame.
fn rgba(pixels: &mut [u8]) -> *const u8 {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    pixels.as_ptr()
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
