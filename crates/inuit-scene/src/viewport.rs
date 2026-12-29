//! Rust reference for `inaug/scene/viewport.in`, also used without the library.
use inuit_core::math::Rect;

pub fn clip_radii(clip: bool, corners: Option<[f32; 4]>, corner_radius: f32) -> Option<[f32; 4]> {
    let radii = corners.unwrap_or([corner_radius; 4]);
    (clip && radii.iter().any(|r| *r > 0.)).then_some(radii)
}

pub fn rounded([x, y, w, h]: [f32; 4], radii: [f32; 4], px: f32, py: f32) -> bool {
    if !Rect::new(x, y, w, h).contains(px, py) {
        return false;
    }
    let (u, v, r) = corner([x, y, w, h], radii, px, py);
    u * u + v * v <= r * r
}

pub(super) fn corner([x, y, w, h]: [f32; 4], radii: [f32; 4], px: f32, py: f32) -> (f32, f32, f32) {
    let r = match (px < x + w * 0.5, py < y + h * 0.5) {
        (true, true) => radii[0],
        (false, true) => radii[1],
        (false, false) => radii[2],
        (true, false) => radii[3],
    }
    .min(w.min(h) * 0.5);
    let u = px - px.max(x + r).min(x + w - r);
    let v = py - py.max(y + r).min(y + h - r);
    (u, v, r)
}

fn pad([focus, blur, dx, dy]: [f32; 4]) -> f32 {
    focus.max(blur + dx.abs().max(dy.abs()))
}

pub fn offscreen(rect: Rect, view: [f32; 4], effects: [f32; 4]) -> bool {
    let pad = pad(effects);
    rect.right() <= view[0] - pad
        || rect.bottom() <= view[1] - pad
        || rect.x >= view[0] + view[2] + pad
        || rect.y >= view[1] + view[3] + pad
}

pub fn visible(rect: Rect, view: Rect, effects: Option<[f32; 4]>) -> Option<Rect> {
    let rect = if let Some(effects) = effects {
        let pad = 1. + pad(effects);
        rect.inflated(pad, pad)
    } else {
        rect
    };
    rect.intersect(view)
}

pub fn outside(start: f32, size: f32, pad: f32, origin: f32, extent: f32) -> bool {
    start + size + pad <= origin || start - pad >= origin + extent
}
