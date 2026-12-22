//! Compare every target byte, including the fourth pixel byte and row padding.

use inuit_abi::{OK, PageExport, RenderRequest, SceneExport, inuit_export_scene};
use inuit_core::color::alpha;
use inuit_core::math::{ceil, floor, sqrt};
use inuit_scene::{DrawRecord, op};
use inuit_soft::{Target, paint};
use inuit_text::{MaskPage, RgbaPage};

#[test]
fn exported_screens_match_the_original_painter() {
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let keycap = include_str!("../../../examples/keycap/keycap.v7.json");
    let scene = include_str!("../../../examples/scene/scene.v7.json");
    // Four points of padding plus two of border keep the child below the arc.
    let at_arc = scene.replace("\"padding\":4.0", "\"padding\":0.0");
    assert_ne!(scene, at_arc);
    for (name, screen, context, width, height) in [
        ("keycap", keycap, r#"{"selected":false,"title":"Ctrl"}"#, 64, 24),
        ("selected", keycap, r#"{"selected":true,"title":"Ctrl"}"#, 64, 24),
        (
            "scene",
            scene,
            include_str!("../../../examples/scene/context.json"),
            160,
            140,
        ),
        ("top-right arc", at_arc.as_str(), include_str!("../../../examples/scene/context.json"), 160, 140),
        ("nested arcs", include_str!("../../../examples/effects/rounded.v7.json"),
            include_str!("../../../examples/effects/scrolled.json"), 160, 140),
    ] {
        let mut scratch = vec![0u8; 1024 * 1024];
        let request = RenderRequest {
            view_ir: screen.as_ptr(),
            view_ir_len: screen.len() as u32,
            context: context.as_ptr(),
            context_len: context.len() as u32,
            width: width as f32,
            height: height as f32,
            scale: 1.0,
            font: font.as_ptr(),
            font_len: font.len() as u32,
            font_index: 0,
            scratch: scratch.as_mut_ptr(),
            scratch_len: scratch.len() as u32,
            pixels: std::ptr::null_mut(),
            stride: 0,
        };
        // SAFETY: SceneExport consists solely of integers and a float.
        let mut export: SceneExport = unsafe { std::mem::zeroed() };
        // SAFETY: the inputs and scratch live throughout export and replay. Export ignores pixels.
        assert_eq!(unsafe { inuit_export_scene(&request, &mut export) }, OK, "{name}");
        // SAFETY: a successful export identifies aligned records and page descriptions
        // in scratch, which is not modified again until both painters finish.
        let (records, pages) = unsafe {
            (
                std::slice::from_raw_parts(
                    scratch[export.record_offset as usize..].as_ptr().cast::<DrawRecord>(),
                    export.records as usize,
                ),
                std::slice::from_raw_parts(
                    scratch[export.page_offset as usize..].as_ptr().cast::<PageExport>(),
                    (export.masks + export.pictures) as usize,
                ),
            )
        };
        assert!(records.iter().any(|r| r.op == op::RECT), "{name}");
        let (masks, pictures) = pages.split_at(export.masks as usize);
        let bytes = |p: &PageExport| &scratch[p.offset as usize..][..p.length as usize];
        let masks: Vec<_> =
            masks.iter().map(|p| MaskPage { width: p.width, height: p.height, pixels: bytes(p) }).collect();
        let pictures: Vec<_> =
            pictures.iter().map(|p| RgbaPage { width: p.width, height: p.height, pixels: bytes(p) }).collect();
        compare(name, width, height, records, &masks, &pictures);
    }
}

#[test]
fn synthetic_rectangles_match_the_original_painter() {
    let base = DrawRecord {
        op: op::RECT,
        rect: [0.0, 0.0, 67.0, 37.0],
        clip: [0.0, 0.0, 67.0, 37.0],
        detail: [0.0; 4],
        color: 0x3179_daff,
        extra: 0xf830_55ad,
        border: 0.0,
    };
    let overlay = DrawRecord {
        rect: [2.25, 1.75, 63.5, 33.75],
        detail: [0.0, 3.25, 12.5, 50.0],
        color: 0xa7f3_2281,
        border: 1.25,
        ..base
    };
    compare("overlap", 67, 37, &[base, overlay, overlay], &[], &[]);
    for rect in [base.rect, overlay.rect, [-3.5, -1.5, 75.0, 41.5], [5.5, 2.0, 0.75, 17.5]] {
        for clip in [base.clip, [3.5, 2.5, 59.0, 31.0], [4.51, 3.49, 54.98, 29.02], [7.5, 5.0, 0.0, 9.0]] {
            for detail in [base.detail, overlay.detail, [8.0; 4]] {
                for border in [0.0, 0.375, 2.0, 20.0] {
                    for (color, extra) in
                        [(base.color, 0xfa15_23ff), (overlay.color, overlay.extra), (0, base.color), (base.color, 0)]
                    {
                        let record = DrawRecord { rect, clip, detail, border, color, extra, ..base };
                        compare("synthetic", 67, 37, &[record], &[], &[]);
                    }
                }
            }
        }
    }
}

fn compare(
    name: &str,
    width: u32,
    height: u32,
    records: &[DrawRecord],
    masks: &[MaskPage<'_>],
    pictures: &[RgbaPage<'_>],
) {
    let stride = width as usize * 4 + 7;
    let mut actual: Vec<_> = (0..stride * height as usize).map(|i| (i * 37) as u8).collect();
    let mut expected = actual.clone();
    paint(records, masks, pictures, &mut Target { pixels: &mut actual, stride, width, height });
    let mut target = Target { pixels: &mut expected, stride, width, height };
    let end = records.iter().position(|r| matches!(r.op, 5 | 6)).unwrap_or(records.len());
    for record in &records[..end] {
        if record.op & 255 == op::RECT {
            original_rect(record, &records[end..], &mut target);
        } else {
            paint(std::slice::from_ref(record), masks, pictures, &mut target);
        }
    }
    if let Some(i) = actual.iter().zip(&expected).position(|(a, b)| a != b) {
        panic!(
            "{name}: row {}, byte {}: got {}, expected {}; {records:?}",
            i / stride,
            i % stride,
            actual[i],
            expected[i]
        );
    }
}

// Frozen scalar reference from 90366f8:crates/inuit-soft/src/lib.rs. Keep the
// distance, coverage and blend arithmetic independent of the production path.
fn original_rect(record: &DrawRecord, table: &[DrawRecord], target: &mut Target<'_>) {
    let [x, y, w, h] = record.rect;
    let [left, top, width, height] = record.clip;
    let right = left + width;
    let bottom = top + height;
    let x0 = floor((x - 0.5).max(left).max(0.0)) as i32;
    let y0 = floor((y - 0.5).max(top).max(0.0)) as i32;
    let x1 = ceil((x + w + 0.5).min(right).min(target.width as f32)) as i32;
    let y1 = ceil((y + h + 0.5).min(bottom).min(target.height as f32)) as i32;
    for py in y0..y1 {
        'sample: for px in x0..x1 {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            if !(cx >= left && cx < right && cy >= top && cy < bottom) {
                continue;
            }
            let mut index = record.op >> 8;
            while index != 0 {
                let shape = table[index as usize - 1];
                assert_eq!((shape.op, shape.color), (6, 1));
                let [x, y, w, h] = shape.rect;
                if cx < x || cy < y || cx >= x + w || cy >= y + h
                    || distance(cx, cy, shape.rect, shape.clip) > 0.
                {
                    continue 'sample;
                }
                assert!(shape.extra < index);
                index = shape.extra;
            }
            let d = distance(cx, cy, record.rect, record.detail);
            let fill = coverage(d);
            if fill == 0 {
                continue;
            }
            let ring = if record.border > 0.0 { fill - coverage(d + record.border) } else { 0 };
            let inner = fill - ring;
            if inner > 0 {
                blend(target, px, py, record.color, inner);
            }
            if ring > 0 {
                blend(target, px, py, record.extra, ring);
            }
        }
    }
}

fn distance(px: f32, py: f32, rect: [f32; 4], radii: [f32; 4]) -> f32 {
    let [x, y, w, h] = rect;
    let half_w = w * 0.5;
    let half_h = h * 0.5;
    let middle_x = x + half_w;
    let middle_y = y + half_h;
    let radius = if px < middle_x {
        if py < middle_y { radii[0] } else { radii[3] }
    } else if py < middle_y {
        radii[1]
    } else {
        radii[2]
    };
    let radius = radius.min(half_w).min(half_h).max(0.0);
    let across = (px - middle_x).abs() - (half_w - radius);
    let down = (py - middle_y).abs() - (half_h - radius);
    sqrt(across.max(0.0) * across.max(0.0) + down.max(0.0) * down.max(0.0)) + across.max(down).min(0.0) - radius
}

fn coverage(d: f32) -> u32 {
    let value = (0.5 - d) * 255.0 + 0.5;
    if value <= 0.0 {
        0
    } else if value >= 255.0 {
        255
    } else {
        value as u32
    }
}

fn blend(target: &mut Target<'_>, px: i32, py: i32, color: u32, strength: u32) {
    let strength = u32::from(alpha(color)) * strength / 255;
    if strength == 0 {
        return;
    }
    let at = py as usize * target.stride + px as usize * 4;
    let Some(pixel) = target.pixels.get_mut(at..at + 4) else {
        return;
    };
    let keep = 255 - strength;
    let rgb = color & 0xffff_ff00;
    for (channel, shift) in [(2usize, 24u32), (1, 16), (0, 8)] {
        let source = ((rgb >> shift) & 0xff) * strength;
        let under = u32::from(pixel[channel]) * keep;
        pixel[channel] = ((source + under + 127) / 255) as u8;
    }
    pixel[3] = 255;
}
