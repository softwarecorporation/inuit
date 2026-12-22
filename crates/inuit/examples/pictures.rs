//! Cost of a live companion frame. See docs/design/pictures.md.
use inuit_gpu::Source;
use inuit_scene::{DrawRecord, op};
use inuit_window::Frames;
use serde_json::{Value, json};
use std::{fs, time::Instant};

#[cfg(target_os = "macos")]
#[path = "../../inuit-gpu/src/damage.rs"]
mod damage;

const W: u32 = 780;
const H: u32 = 1688;

fn main() {
    let template = include_str!("../../../examples/companion/CompanionScreen.inui");
    let ir = inuit_crepus::lower_for_inuit(template).unwrap();
    let font = fs::read("/System/Library/Fonts/Supplemental/Arial.ttf").unwrap();
    let original = include_str!("../../../examples/companion/context.json");
    let mut list: Value = serde_json::from_str(original).unwrap();
    let items = list["items"].as_array().unwrap();
    list["items"] = (0..320)
        .map(|i| {
            let mut row = items[i % items.len()].clone();
            row["id"] = json!(i);
            row
        })
        .collect();
    let mut scroll = |y| {
        list["inuit"] = json!({"scroll":{"screen/#0": y}});
        list.to_string()
    };
    for (name, pair) in [
        (
            "edit",
            [original.to_owned(), original.replace("Ridge map", "Ridge map!")],
        ),
        ("scroll", [scroll(400), scroll(412)]),
    ] {
        if let Some(dir) = std::env::args_os().nth(1) {
            let dir = std::path::Path::new(&dir);
            fs::write(dir.join("companion.ir"), &ir).unwrap();
            for (i, data) in pair.iter().enumerate() {
                fs::write(dir.join(format!("{name}{i}.json")), data).unwrap();
            }
        }
        let host = inuit::Host::with_room(font.clone(), 0, 32 << 20).unwrap();
        let mut live = inuit::ScreenFrames::from_ir(host, ir.as_bytes().to_vec(), pair[0].as_bytes()).unwrap();
        let handle = live.handle();
        let mut reference = inuit::Host::with_room(font.clone(), 0, 32 << 20).unwrap();
        let expected = pair
            .each_ref()
            .map(|data| inuit::software(&reference.frame(ir.as_bytes(), data.as_bytes(), 390., 844., 2.).unwrap()));
        assert!(expected[0] != expected[1], "{name} did not move");
        let mut pixels = vec![0; expected[0].len()];
        let mut previous = Vec::new();
        #[cfg(target_os = "macos")]
        let metal = inuit_gpu::Renderer::new().unwrap();
        for backend in [
            "software",
            #[cfg(target_os = "macos")]
            "metal",
        ] {
            let mut times = Vec::new();
            let mut paint = Vec::new();
            let mut marks = Vec::new();
            for i in 0..72 {
                let side = i % 2;
                let start = Instant::now();
                handle.set_data(pair[side].as_bytes()).unwrap();
                live.frame(390., 844., 2., &[], &mut |source| {
                    let ready = Instant::now();
                    let area = match backend {
                        #[cfg(target_os = "macos")]
                        "metal" => {
                            pixels = metal.render(&source, W, H).unwrap().pixels;
                            None
                        }
                        _ => Some(inuit_soft::repaint(
                            (i != 0 && marks == source.marks && marks.len() == source.masks.len()
                                && !marks.contains(&0)).then_some(previous.as_slice()),
                            source.records,
                            &(source.masks, source.pictures),
                            &mut inuit_soft::Target {
                                pixels: &mut pixels,
                                width: W,
                                height: H,
                                stride: W as usize * 4,
                            },
                        )),
                    };
                    let end = Instant::now();
                    if i >= 10 {
                        assert_eq!(marks, source.marks);
                    } else {
                        marks = source.marks.to_vec();
                    }
                    if side == 1 && i >= 10 {
                        times.push((end - start).as_secs_f64() * 1e6);
                        paint.push((end - ready).as_secs_f64() * 1e6);
                        if i == 11 {
                            let (count, damaged) = replay(&previous, &source, area);
                            println!(
                                "{name} {backend}: {count}/{} records, {damaged} pixels",
                                source.records.len()
                            );
                        }
                    }
                    if area.is_some() {
                        assert!(pixels == expected[side]);
                    } else {
                        assert!(
                            pixels
                                .chunks_exact(4)
                                .zip(expected[side].chunks_exact(4))
                                .all(|(a, b)| (0..3).all(|c| a[c].abs_diff(b[c]) <= 4))
                        );
                    }
                    previous.clear();
                    previous.extend_from_slice(source.records);
                })
                .unwrap();
            }
            times.sort_by(f64::total_cmp);
            paint.sort_by(f64::total_cmp);
            assert_eq!(times.len(), 31);
            println!("{name} {backend}: {:.1} us, paint {:.1} us", times[15], paint[15]);
        }
    }
}

// These fixtures have only fills and glyphs. Count clipped bounds, not ink.
fn replay(old: &[DrawRecord], source: &Source<'_>, area: Option<u64>) -> (usize, u64) {
    let new = source.records;
    assert!(
        old.iter()
            .chain(new)
            .all(|r| matches!(r.operation(), op::RECT | op::BLIT))
    );
    #[cfg(target_os = "macos")]
    if area.is_none() {
        let screen = damage::Region::screen(W, H);
        if let Some(regions) = damage::changes(old, new, screen) {
            let count = regions
                .iter()
                .map(|region| new.iter().filter(|r| region.meets(r)).count())
                .sum();
            let pixels = regions
                .iter()
                .map(|region| {
                    let s = region.scissor();
                    (s.width * s.height) as u64
                })
                .sum();
            return (count, pixels);
        }
        let first = new[0];
        assert!(
            first.operation() == op::RECT
                && first.detail == [0.; 4]
                && first.border == 0.
                && first.clip_index() == 0
                && first.color & 255 == 255
                && first.rect == [0., 0., W as f32, H as f32]
                && first.clip == first.rect
        );
        return (new.len() - 1, u64::from(W * H));
    }
    let bounds = |r: &DrawRecord| {
        let [x, y, w, h] = r.rect;
        let [l, t, cw, ch] = r.clip;
        let pad = if r.operation() == op::RECT { 0.5 } else { 0. };
        [
            (x - pad).max(l) as u32,
            (y - pad).max(t) as u32,
            ((x + w + pad).min(l + cw).ceil() as u32).min(W),
            ((y + h + pad).min(t + ch).ceil() as u32).min(H),
        ]
    };
    let [mut left, mut top, mut right, mut bottom] = [W, H, 0, 0];
    for i in 0..old.len().max(new.len()) {
        if old.get(i) == new.get(i) {
            continue;
        }
        for draw in [old.get(i), new.get(i)].into_iter().flatten() {
            let [l, t, r, b] = bounds(draw);
            if l < r && t < b {
                left = left.min(l);
                top = top.min(t);
                right = right.max(r);
                bottom = bottom.max(b);
            }
        }
    }
    let pixels = u64::from((right - left) * (bottom - top));
    assert_eq!(area, Some(pixels));
    let count = new
        .iter()
        .filter(|draw| {
            let [l, t, r, b] = bounds(draw);
            l.max(left) < r.min(right) && t.max(top) < b.min(bottom)
        })
        .count();
    (count, pixels)
}
