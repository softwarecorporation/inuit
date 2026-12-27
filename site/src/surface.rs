//! The art has a layout box. The fabric and its input span the viewport.
use super::{Dot, DrawRecord, SCENE, Scene, W, mark};

pub struct Surface {
    pub size: (usize, usize),
    pub art: [f32; 4],
    scale: f32,
    quiet: Vec<[f32; 4]>,
}

impl Surface {
    pub const POSTER: Self = Self {
        size: (W, 1080),
        art: [0., 0., W as f32, 1080.],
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
            let x = col as f32 * gap;
            let ridge = (x / w * 6. + 1.).sin() * 0.038 + (x / w * 11.).sin() * 0.024;
            for row in -2..=(h / gap).ceil() as i32 + 2 {
                let v = row as f32 * gap / h;
                let fold = (1. - ((v - 0.87) * 6.).abs()).max(0.);
                let y = h * (v + ridge * (0.28 + fold));
                scene.net.push(Dot {
                    home: [x, y],
                    depth: fold * fold,
                    ..Dot::default()
                });
            }
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn artwork(left: f32, top: f32, width: f32, height: f32) {
    SCENE.with_borrow_mut(|scene| {
        scene.surface.art = [left, top, width, height];
        scene.surface.quiet.clear();
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn protect(left: f32, top: f32, right: f32, bottom: f32) {
    SCENE.with_borrow_mut(|scene| scene.surface.quiet.push([left, top, right, bottom]));
}

impl Scene {
    pub fn weave(&mut self, dt: f32, still: bool, ink: u32) {
        let radius = self.surface.radius();
        for dot in &mut self.net {
            let (x, y, lift) = dot.displace(dot.home, self.cursor, self.anchor, radius, dt, still);
            let strength = (dot.depth * 0.32 + lift).min(1.);
            if strength > 0.01 {
                let d = (1.4 + 1.9 * lift) * self.surface.scale;
                let color = (ink & !255) | (strength * 255.) as u32;
                self.records.push(self.surface.dot(x, y, d, color));
            }
        }
    }
}
