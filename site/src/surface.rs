//! The art has a layout box. The fabric and its input span the viewport.
use super::{Dot, DrawRecord, SCENE, Scene, W, mark};

pub struct Surface {
    pub size: (usize, usize),
    pub art: [f32; 5],
    scale: f32,
    quiet: Vec<[f32; 4]>,
}

impl Surface {
    pub const POSTER: Self = Self {
        size: (W, 1080),
        art: [0., 0., W as f32, 540., 1080.],
        scale: 1.,
        quiet: Vec::new(),
    };

    pub fn radius(&self) -> f32 {
        (self.size.0 as f32 * 0.13).clamp(90. * self.scale, 158. * self.scale)
    }

    pub fn dot(&self, x: f32, y: f32, diameter: f32, color: u32) -> DrawRecord {
        let (width, height) = self.size;
        // Only soften the ink, never clip a strand at the edge of a paragraph.
        let feather = 48. * self.scale;
        let mut distance = feather;
        for &[left, top, right, bottom] in &self.quiet {
            distance = distance.min((left - x).max(x - right).max(top - y).max(y - bottom));
        }
        let alpha = (color & 255) as f32 * (0.09 + 0.91 * distance.max(0.) / feather);
        let clip = [0., 0., width as f32, height as f32];
        mark(x, y, diameter, clip, (color & !255) | alpha.round() as u32)
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn viewport(width: usize, height: usize, scale: f32) {
    SCENE.with_borrow_mut(|scene| {
        let surface = &mut scene.surface;
        surface.size = (width, height);
        surface.scale = scale;
        scene.net.clear();
        let (w, h) = (width as f32, height as f32);
        let gap = (w * h / 8000.).sqrt().max(11. * scale);
        for col in 0..=(w / gap).ceil() as usize {
            for row in 0..=(h / gap).ceil() as usize {
                scene.net.push(Dot {
                    home: [
                        col as f32 * gap,
                        (row as f32 + (col % 2) as f32 * 0.5) * gap,
                    ],
                    ..Dot::default()
                });
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn artwork(left: f32, top: f32, width: f32, centre: f32, band: f32) {
    SCENE.with_borrow_mut(|scene| {
        scene.surface.art = [left, top, width, centre, band];
        scene.surface.quiet.clear();
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn protect(left: f32, top: f32, right: f32, bottom: f32) {
    SCENE.with_borrow_mut(|scene| scene.surface.quiet.push([left, top, right, bottom]));
}

impl Scene {
    // Reveal the unprinted margins only when picked up in empty space. Never
    // draw a second pattern underneath the igloo, lettering or tide.
    pub fn weave(&mut self, dt: f32, still: bool) {
        let radius = self.surface.radius();
        for dot in &mut self.net {
            let (x, y, lift) = dot.displace(dot.home, self.cursor, self.anchor, radius, dt, still);
            if lift > 0.01 {
                let d = (1.4 + 1.9 * lift) * self.surface.scale;
                let color = 0x10101000 | (lift * 255.) as u32;
                self.records.push(self.surface.dot(x, y, d, color));
            }
        }
    }
}
