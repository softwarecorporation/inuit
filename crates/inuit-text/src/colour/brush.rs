//! COLR paints sampled in local font units, before the layer transform.
use alloc::vec::Vec;
use inuit_core::math::{floor, sqrt};
use ttf_parser::{
    NormalizedCoordinate, RgbaColor,
    colr::{ColorStop, GradientExtend, Paint},
};

pub(super) enum Brush {
    Solid(RgbaColor),
    Linear {
        x0: f32,
        y0: f32,
        nx: f32,
        ny: f32,
        line: Line,
    },
    Radial {
        x0: f32,
        y0: f32,
        r0: f32,
        dx: f32,
        dy: f32,
        dr: f32,
        line: Line,
    },
}

impl Brush {
    pub(super) fn new(paint: Paint<'_>, coords: &[NormalizedCoordinate]) -> Option<Self> {
        Some(match paint {
            Paint::Solid(color) => Self::Solid(color),
            Paint::LinearGradient(g) => {
                // P0 to P2 follows a line of constant colour. Scale its normal
                // so that P1 is at offset one, even for a skew gradient.
                let (nx, ny) = (g.y2 - g.y0, g.x0 - g.x2);
                let scale = nx * (g.x1 - g.x0) + ny * (g.y1 - g.y0);
                if scale == 0.0 {
                    return None;
                }
                Self::Linear {
                    x0: g.x0,
                    y0: g.y0,
                    nx: nx / scale,
                    ny: ny / scale,
                    line: Line::new(g.extend, g.stops(0, coords))?,
                }
            }
            Paint::RadialGradient(g) => Self::Radial {
                x0: g.x0,
                y0: g.y0,
                r0: g.r0,
                dx: g.x1 - g.x0,
                dy: g.y1 - g.y0,
                dr: g.r1 - g.r0,
                line: Line::new(g.extend, g.stops(0, coords))?,
            },
            Paint::SweepGradient(_) => return None,
        })
    }

    pub(super) fn sample(&self, x: f32, y: f32) -> RgbaColor {
        match *self {
            Self::Solid(color) => color,
            Self::Linear {
                x0,
                y0,
                nx,
                ny,
                ref line,
            } => line.at((x - x0) * nx + (y - y0) * ny),
            Self::Radial {
                x0,
                y0,
                r0,
                dx,
                dy,
                dr,
                ref line,
            } => {
                let (x, y) = (x - x0, y - y0);
                let distance2 = x * x + y * y;
                if dx == 0.0 && dy == 0.0 && dr != 0.0 {
                    return line.at((sqrt(distance2) - r0) / dr);
                }

                // Solve |point - t * delta|² = (r0 + t * dr)². The last
                // circle to reach this point with a nonnegative radius wins.
                let a = dx * dx + dy * dy - dr * dr;
                let b = x * dx + y * dy + r0 * dr;
                let c = distance2 - r0 * r0;
                let disc = b * b - a * c;
                let clear = RgbaColor::new(0, 0, 0, 0);
                if disc < 0.0 || (a == 0.0 && b == 0.0) {
                    return clear;
                }
                let t = if a == 0.0 {
                    c / (2.0 * b)
                } else {
                    let root = sqrt(disc).copysign(a);
                    let later = (b + root) / a;
                    if r0 + later * dr < 0.0 {
                        (b - root) / a
                    } else {
                        later
                    }
                };
                if r0 + t * dr < 0.0 { clear } else { line.at(t) }
            }
        }
    }
}

pub(super) struct Line {
    extend: GradientExtend,
    stops: Vec<ColorStop>,
}

impl Line {
    fn new(extend: GradientExtend, stops: impl Iterator<Item = ColorStop>) -> Option<Self> {
        let mut stops: Vec<_> = stops.collect();
        stops.first()?;
        // Preserve the order of coincident stops at hard edges.
        stops.sort_by(|a, b| a.stop_offset.total_cmp(&b.stop_offset));
        Some(Self { extend, stops })
    }

    fn at(&self, mut t: f32) -> RgbaColor {
        let first = self.stops[0];
        let last = self.stops[self.stops.len() - 1];
        let start = first.stop_offset;
        let span = last.stop_offset - start;
        if span > 0.0 && (t < start || t > last.stop_offset) {
            let u = (t - start) / span;
            t = match self.extend {
                GradientExtend::Pad => t,
                GradientExtend::Repeat => start + span * (u - floor(u)),
                GradientExtend::Reflect => {
                    start + span * (1.0 - (u - 2.0 * floor(u * 0.5) - 1.0).abs())
                }
            };
        }
        let i = self.stops.partition_point(|s| s.stop_offset <= t);
        if i == 0 {
            return first.color;
        }
        if i == self.stops.len() {
            return last.color;
        }
        let (a, b) = (self.stops[i - 1], self.stops[i]);
        let f = (t - a.stop_offset) / (b.stop_offset - a.stop_offset);
        let (a, b) = (a.color, b.color);
        // Interpolate premultiplied channels, returning straight RGBA for over().
        let left = (1.0 - f) * f32::from(a.alpha);
        let right = f * f32::from(b.alpha);
        let alpha = left + right;
        if alpha == 0.0 {
            return RgbaColor::new(0, 0, 0, 0);
        }
        let mix = |x: u8, y: u8| ((left * f32::from(x) + right * f32::from(y)) / alpha + 0.5) as u8;
        RgbaColor::new(
            mix(a.red, b.red),
            mix(a.green, b.green),
            mix(a.blue, b.blue),
            (alpha + 0.5) as u8,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fade(extend: GradientExtend) -> Line {
        let stops = [
            ColorStop {
                stop_offset: 0.75,
                color: RgbaColor::new(0, 0, 255, 0),
            },
            ColorStop {
                stop_offset: 0.25,
                color: RgbaColor::new(255, 0, 0, 255),
            },
        ];
        Line::new(extend, stops.into_iter()).unwrap()
    }

    #[test]
    fn linear_offset_is_relative_to_the_start_point() {
        let brush = Brush::Linear {
            x0: 10.0,
            y0: 20.0,
            nx: 0.25,
            ny: -0.25,
            line: fade(GradientExtend::Pad),
        };
        assert_eq!(brush.sample(13.0, 21.0).alpha, 128);
        assert_eq!(brush.sample(13.0, 23.0).alpha, 255);
    }

    #[test]
    fn concentric_fade_keeps_the_opaque_hue() {
        let brush = Brush::Radial {
            x0: 10.0,
            y0: 20.0,
            r0: 1.0,
            dx: 0.0,
            dy: 0.0,
            dr: 8.0,
            line: fade(GradientExtend::Pad),
        };
        assert_eq!(brush.sample(13.0, 24.0), RgbaColor::new(255, 0, 0, 128));
        assert_eq!(brush.sample(10.0, 20.0).alpha, 255);
    }

    #[test]
    fn moving_circle_uses_the_later_intersection() {
        let brush = Brush::Radial {
            x0: 0.0,
            y0: 0.0,
            r0: 2.0,
            dx: 8.0,
            dy: 0.0,
            dr: 0.0,
            line: fade(GradientExtend::Pad),
        };
        assert_eq!(brush.sample(2.0, 0.0).alpha, 128);
        assert_eq!(brush.sample(2.0, 3.0).alpha, 0);
    }

    #[test]
    fn extend_uses_the_actual_stop_interval() {
        assert_eq!(fade(GradientExtend::Repeat).at(0.125).alpha, 64);
        assert_eq!(fade(GradientExtend::Reflect).at(0.125).alpha, 191);
        assert_eq!(fade(GradientExtend::Reflect).at(0.875).alpha, 64);
    }
}
