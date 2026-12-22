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
        .chain(std::iter::once_with(rounded_rows)),
    );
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
