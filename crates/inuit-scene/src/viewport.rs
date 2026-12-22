//! Rust reference for `inaug/scene/viewport.in`, also used without the library.
use inuit_core::math::Rect;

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
