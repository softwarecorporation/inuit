//! Sample the igloo once. The same points unfold into a moving snowfield.
use super::{Dot, SCENE, W, render};
use std::f32::consts::{FRAC_PI_2, TAU};

// A narrow white joint followed by the shaded edge of a block.
fn joint(course: f32) -> f32 {
    let seam = course.rem_euclid(1.);
    (1. - (seam - 0.09).abs() * 12.).max(0.) * 2.6 - (1. - seam.min(1. - seam) * 12.).max(0.) * 6.
}

// Orthographic view tilted down over a hemisphere and an arched entrance.
// x points right, z points toward the viewer, height is (z * sin - y) / cos.
fn ice(x: f32, y: f32) -> Option<f32> {
    let (sin, cos) = 0.25_f32.sin_cos();
    let height = |z| (z * sin - y) / cos;
    let radius = 546.;
    let depth = (radius * radius - x * x - y * y).sqrt();
    let dome = depth * cos + y * sin;

    // The tunnel projects toward the lower left. q is distance across its mouth.
    let (a, b) = (0.6, 0.8);
    let (end, outer, sill) = (762., 177., 121.);
    let front = (end + a * x) / b;
    let across = |z| b * x + a * z;
    let q = across(front);
    let h = height(front);
    let arch = q.hypot((h - sill).max(0.));
    if h >= 0. && arch <= outer {
        if arch < 114. {
            return Some(10.2);
        }
        let blocks = if h < sill {
            (h - sill) / 61.
        } else {
            (h - sill).atan2(q.abs()) * 7. / FRAC_PI_2
        };
        return Some(4.4 + q / outer + joint(blocks) + 2. * (arch - 142.).abs() / 35.);
    }

    // Solve q² + (height - sill)² = outer² above the straight walls.
    let mut z = (outer - b * x) / a;
    if height(z) > sill {
        let slope = sin / cos;
        let top = y / cos + sill;
        let aa = a * a + slope * slope;
        let bb = slope * top - a * b * x;
        let cc = (b * x).powi(2) + top * top - outer * outer;
        z = (bb + (bb * bb - aa * cc).sqrt()) / aa;
    }
    let along = b * z - a * x;
    if (0.0..=end).contains(&along) && height(z) >= 0. && (dome.is_nan() || z >= dome) {
        let arc = ((height(z) - sill) / outer).min(1.);
        let course = if arc > 0. {
            arc.asin() * 4.5
        } else {
            arc * 2.9
        };
        return Some(7.7 - 4.7 * arc.max(0.) + joint(course) + joint((end - along) / 104.));
    }

    let h = height(dome);
    if depth.is_nan() || h < 0. {
        return None;
    }
    let latitude = (h / radius).min(1.).asin() * 8. / FRAC_PI_2;
    let row = (latitude as usize).min(7);
    let blocks = [20., 20., 18., 16., 14., 11., 8., 4.][row];
    let longitude = x.atan2(dome) * blocks / TAU + row as f32 * 0.5;
    let light = (0.79 * h - 0.55 * x + 0.19 * dome) / radius;
    let rim = (1. - depth / 125.).max(0.);
    Some(8.1 - 5.8 * light + 2.7 * rim + joint(latitude) + joint(longitude))
}

#[unsafe(no_mangle)]
pub extern "C" fn snow_points() -> usize {
    SCENE.with_borrow_mut(|scene| {
        scene.dots.clear();
        for col in 0..180 {
            let start = scene.dots.len();
            for row in 0..135 {
                let x = (8 * col + 4) as f32;
                let y = (8 * row + 2 + (col % 2) * 4) as f32;
                let (dx, dy) = (x - 740., y - 696.);
                let diameter = if let Some(d) = ice(dx, dy) {
                    d.clamp(0.75, 10.2)
                } else {
                    let shadow = 1. - ((dx - 72.) / 592.).powi(2) - ((dy - 22.) / 182.).powi(2);
                    let door = 1. - ((dx + 410.) / 248.).powi(2) - ((dy - 137.) / 106.).powi(2);
                    let d = (shadow * 8.).max(door * 6.);
                    if d < 1. {
                        continue;
                    }
                    d
                };
                scene.dots.push(Dot {
                    home: [x, y],
                    diameter,
                    ..Dot::default()
                });
            }
            // Keep neighbours together as the dome opens. The top of each column
            // becomes the far edge of the sheet, its shadow the near edge.
            let column = &mut scene.dots[start..];
            let height = column.len() as f32;
            for (row, dot) in column.iter_mut().enumerate() {
                dot.depth = (row as f32 + 0.25 + (col % 2) as f32 * 0.5) / height;
            }
        }
        scene.dots.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn snow(blend: f32, time: f32, dt: f32, still: bool) -> *const u8 {
    SCENE.with_borrow_mut(|scene| {
        scene.records.clear();
        scene.weave(dt, still, 0x101010ff);
        let surface = &scene.surface;
        let (width, height) = surface.size;
        let [left, top, span, _] = surface.art;
        let scale = span / W as f32;
        let count = scene.dots.len() as f32;
        let wind = (time % 8.) * 700. - 360.;
        for (i, dot) in scene.dots.iter_mut().enumerate() {
            let u = (i as f32 + 0.5) / count;
            let v = dot.depth;
            let [mut x, mut y] = dot.home;
            let mut d = dot.diameter;
            // A passing gust lifts the lighter grains furthest from the surface.
            let phase = (x + 0.38 * (y - 540.) - wind) / 220.;
            if phase.abs() < 1. && blend < 1. {
                let lift = (1. - phase * phase).powi(2) * (1. - blend);
                x += lift * 25.;
                y -= lift * (11. - d) * (1. + 2.5 * v);
                d *= 1. - 0.25 * lift;
            }
            x = left + x * scale;
            y = top + y * scale;
            if blend > 0. {
                let t = blend + 1.6 * blend * (1. - blend) * (0.5 - v);
                let curl = 4. * t * (1. - t);
                let crest = (7. * u + 3.6 * v + time * 0.58).sin();
                let gust = (13. * u - 2. * v - time * 0.41).cos();
                let across = width as f32 * (0.5 + (u - 0.5) * 1.18)
                    + ((v - 0.5) * 126. + 34. * crest) * scale;
                // On wide screens the left bank dips below the copy.
                let bank = ((0.65 - u) * 2.6).clamp(0., 1.) * (left / span).min(1.);
                let down = 304. + v * 490. + 146. * crest + 65. * gust + bank * 530.;
                x += (across - x) * t + curl * (v - 0.5) * (92. - 68. * u) * scale;
                y += (top + down * scale - y) * t - curl * (1. - v) * 98. * scale;
                d += (2.1 + 5.1 * v - d) * t * (2. - t);
            }
            let (x, y, energy) = dot.displace(
                [x, y],
                scene.cursor,
                scene.anchor,
                surface.radius(),
                dt,
                still,
            );
            if y > -8. && y < height as f32 + 8. {
                scene
                    .records
                    .push(surface.dot(x, y, d * (1. - energy * 0.15) * scale, 0x101010ff));
            }
        }
        // Equal RGB channels let us present the opaque BGRX buffer as RGBA.
        render(scene, width, height, [255; 4]);
        scene.pixels.as_ptr()
    })
}
