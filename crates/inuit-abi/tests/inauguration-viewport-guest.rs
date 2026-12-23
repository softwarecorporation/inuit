#[path = "common/guest.rs"]
mod guest;
#[path = "../../inuit-scene/tests/common/viewport.rs"]
mod viewport;

#[test]
fn guest_viewport_matches_rust() {
    guest::compare(
        "viewport",
        std::iter::once_with(|| {
            let mut bytes = b"INUITCG1".to_vec();
            bytes.extend(26u32.to_le_bytes());
            bytes.extend(0u32.to_le_bytes());
            let mut count = 0u32;
            for case in viewport::cases() {
                for n in case.rect.into_iter().chain(case.view).chain(case.effects) {
                    bytes.extend(u64::from(n.to_bits()).to_le_bytes());
                }
                for word in case.expected() {
                    bytes.extend(word.to_le_bytes());
                }
                count += 1;
            }
            bytes[12..16].copy_from_slice(&count.to_le_bytes());
            bytes
        })
        .chain(std::iter::once_with(rounded_samples))
        .chain(std::iter::once_with(rounded_rows))
        .chain(std::iter::once_with(scroll_interiors)),
    );
}

fn scroll_interiors() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(36u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    for (rect, radii, motion, interior) in [
        (
            [3.25f32, 4., 90., 510.],
            [8., 8., 12., 12.],
            1,
            [16, 0, 81, 600],
        ),
        (
            [4., 3.25, 510., 90.],
            [8., 12., 12., 8.],
            2,
            [0, 16, 600, 81],
        ),
        ([12.5, 6., 80., 507.], [6., 5., 4., 4.], 1, [15, 8, 91, 511]),
        (
            [12.5, 6., 80., 507.],
            [6., 40., 4., 4.],
            3,
            [15, 18, 80, 511],
        ),
        ([-7., -3., 240., 240.], [500.; 4], 3, [29, 33, 197, 201]),
        ([-100., -100., 40., 40.], [10.; 4], 3, [0, 0, -63, -63]),
    ] {
        for n in 0..=128i32 {
            let bounds = [n, n, 600 - n, 600 - n];
            let [l, t, r, b] = interior;
            let edges = [l.max(n), t.max(n), r.min(600 - n), b.min(600 - n)];
            let hit = edges[0] < edges[2] && edges[1] < edges[3];
            if let Some(native) = inuit_inaug::viewport() {
                let shift = [-128 * (motion & 1), -128 * (motion & 2)];
                assert_eq!(
                    native.scroll_interior(rect, radii, shift, bounds),
                    hit.then_some(edges)
                );
            }
            for value in rect.into_iter().chain(radii) {
                bytes.extend(u64::from(value.to_bits()).to_le_bytes());
            }
            for word in [motion]
                .into_iter()
                .chain(bounds)
                .chain([i32::from(hit)])
                .chain(edges)
            {
                bytes.extend(i64::from(word).to_le_bytes());
            }
            count += 1;
        }
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

fn rounded_samples() -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(30u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    for sample in viewport::samples() {
        for n in sample
            .rect
            .into_iter()
            .chain(sample.radii)
            .chain(sample.point)
        {
            bytes.extend(u64::from(n.to_bits()).to_le_bytes());
        }
        bytes.extend(u64::from(sample.expected()).to_le_bytes());
        count += 1;
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

fn rounded_rows() -> Vec<u8> {
    use inuit_scene::{DrawRecord, inside_clips};
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(31u32.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    for (rect, radii) in [
        ([0.5, 0.5, 100., 60.], [5., 20.25, 0., 44.]),
        ([-4.25, -1.5, 64.75, 33.25], [100.; 4]),
        ([40.5, 6.5, 1., 1.], [0.; 4]),
        ([24., 1., 0., 60.], [0.; 4]),
        ([8388544., 0., 64., 64.], [32.; 4]),
    ] {
        let table = [DrawRecord::rounded_clip(rect, radii, 0)];
        for [left, right] in [
            [0usize, 128],
            [10, 31],
            [40, 41],
            [63, 100],
            [8388544, 8388608],
        ] {
            for row in -1..=64 {
                let y = row as f32 + 0.5;
                let mut hits =
                    (left..right).filter(|&x| inside_clips(&table, 1, x as f32 + 0.5, y));
                let first = hits.next();
                let expected = first.map(|x| [x, hits.next_back().unwrap_or(x) + 1]);
                if let Some(native) = inuit_inaug::viewport() {
                    let mut span = [left, right];
                    assert_eq!(
                        native.clip_row(rect, radii, y, &mut span),
                        Some(expected.is_some())
                    );
                    assert_eq!(span, expected.unwrap_or([left, right]));
                }
                for n in rect.into_iter().chain(radii).chain([y]) {
                    bytes.extend(u64::from(n.to_bits()).to_le_bytes());
                }
                for word in [left, right, usize::from(expected.is_some())]
                    .into_iter()
                    .chain(expected.unwrap_or([left, right]))
                {
                    bytes.extend((word as u64).to_le_bytes());
                }
                count += 1;
            }
        }
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}
