use super::{DrawRecord, Instant, black_box, languages, rounds};
use inuit_scene::op;

type Area = [u32; 4];
unsafe extern "C" {
    fn in_discover(a: *const DrawRecord, n: usize, b: *const DrawRecord, m: usize, out: &mut Area);
    fn zig_discover(a: *const DrawRecord, n: usize, b: *const DrawRecord, m: usize, out: &mut Area);
}

// A fixture-specific peer of the two ports. The oracle is the region from
// production repaint, which also checks the resulting pixels against fresh paint.
fn scan(lang: usize, old: &[DrawRecord], new: &[DrawRecord], out: &mut Area) {
    if lang != 0 {
        let f = if lang == 1 { zig_discover } else { in_discover };
        unsafe { f(old.as_ptr(), old.len(), new.as_ptr(), new.len(), out) };
        return;
    }
    let mut area = [780, 1688, 0, 0];
    for i in 0..old.len().max(new.len()) {
        let (a, b) = (old.get(i), new.get(i));
        if a == b {
            continue;
        }
        for draw in [a, b].into_iter().flatten() {
            let margin = if draw.op == op::RECT { 0.5 } else { 0. };
            let [x, y, w, h] = draw.rect;
            let [cx, cy, cw, ch] = draw.clip;
            let l = (x - margin).max(cx).floor() as u32;
            let t = (y - margin).max(cy).floor() as u32;
            let r = (x + w + margin).min(cx + cw).min(780.).ceil() as u32;
            let b = (y + h + margin).min(cy + ch).min(1688.).ceil() as u32;
            if l < r && t < b {
                area = [
                    area[0].min(l),
                    area[1].min(t),
                    area[2].max(r),
                    area[3].max(b),
                ];
            }
        }
    }
    *out = if area[2] == 0 { [0; 4] } else { area };
}

pub fn measure(n: usize, cycles: usize, frames: [&[DrawRecord]; 4], regions: [Area; 4]) -> String {
    // The ports compare all 64 bytes, so reject noncanonical float encodings.
    for &draw in frames.iter().flat_map(|frame| frame.iter()) {
        assert!(matches!(draw.op, op::RECT | op::BLIT));
        for v in draw
            .rect
            .into_iter()
            .chain(draw.clip)
            .chain(draw.detail)
            .chain([draw.border])
        {
            assert!(v.is_finite() && v.to_bits() != 0x80000000);
        }
    }
    for (lang, name) in languages() {
        let mut out = [u32::MAX; 4];
        scan(lang, frames[0], frames[0], &mut out);
        assert_eq!(out, [0; 4], "{name} unchanged");
        for (i, expected) in regions.iter().enumerate() {
            out.fill(u32::MAX);
            scan(lang, frames[i], frames[(i + 1) % 4], &mut out);
            assert_eq!(&out, expected, "{name} transition {i}");
        }
    }
    let mut out = vec![[[u32::MAX; 4]; 4]; cycles];
    rounds(n, &format!("Damage discovery × {}", cycles * 4), |lang| {
        out.fill([[u32::MAX; 4]; 4]);
        #[cfg(feature = "memory")]
        crate::memory::prepared(size_of_val(out.as_slice()));
        let start = Instant::now();
        for cycle in &mut out {
            for (i, area) in cycle.iter_mut().enumerate() {
                scan(
                    lang,
                    black_box(frames[i]),
                    black_box(frames[(i + 1) % 4]),
                    area,
                );
            }
        }
        let ms = start.elapsed().as_secs_f64() * 1000.;
        #[cfg(feature = "memory")]
        crate::memory::checkpoint("calls");
        let differences = out
            .iter()
            .flatten()
            .zip(regions.iter().cycle())
            .filter(|(a, b)| a != b)
            .count();
        (ms, differences)
    })
}
