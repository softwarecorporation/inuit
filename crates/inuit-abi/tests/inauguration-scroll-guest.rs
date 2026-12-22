#[path = "common/guest.rs"]
mod guest;

fn cases(kind: u32, rows: impl Iterator<Item = [i64; 6]>) -> Vec<u8> {
    let mut bytes = b"INUITCG1".to_vec();
    bytes.extend(kind.to_le_bytes());
    bytes.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    for row in rows {
        for word in row {
            bytes.extend(word.to_le_bytes());
        }
        count += 1;
    }
    bytes[12..16].copy_from_slice(&count.to_le_bytes());
    bytes
}

#[test]
fn scroll_plans_match_on_host_and_guest() {
    let host = inuit_inaug::scroll();
    let bits = |x: f32| i64::from(x.to_bits());
    let positions = [
        -4194305.,
        -4194304.,
        -128.,
        -0.5,
        -0.,
        0.,
        1.,
        127.25,
        4194304.,
        4194305.,
        f32::INFINITY,
        f32::NAN,
    ];
    let deltas = cases(
        32,
        positions.into_iter().flat_map(|a| {
            positions.map(move |b| {
                let valid = |x: f32| x.abs() <= 4194304. && x.fract() == 0.;
                let expected = if valid(a) && valid(b) {
                    (b - a) as i64
                } else {
                    521
                };
                if let Some(plan) = host {
                    assert_eq!(
                        (plan.delta)(bits(a) as usize, bits(b) as usize, 521) as i64,
                        expected,
                        "{a} → {b}"
                    );
                }
                [bits(a), bits(b), 521, 0, 0, expected]
            })
        }),
    );
    let mut axes = Vec::new();
    for a in [-129.75f32, -0.75, 0., 0.1, 3.5, 127.25, 4194000.] {
        for shift in [-129, -5, -1, 1, 6, 128] {
            let d = shift as f32;
            for b in [a + d, a + d + 0.25] {
                for width in [1., 8., 37.25, 128.1] {
                    for mask in [false, true] {
                        let translated = |x: f32, y: f32| x + d == y && y - d == x;
                        let same = translated(a, b)
                            && if mask {
                                a.trunc() + d == b.trunc()
                            } else {
                                translated(a + width / 2., b + width / 2.)
                            };
                        if let Some(plan) = host {
                            assert_eq!(
                                (plan.axis)(
                                    bits(a) as usize,
                                    bits(b) as usize,
                                    bits(width) as usize,
                                    shift,
                                    mask as usize
                                ),
                                same as usize
                            );
                        }
                        axes.push([
                            bits(a),
                            bits(b),
                            bits(width),
                            shift as i64,
                            mask as i64,
                            same as i64,
                        ]);
                    }
                }
            }
        }
    }
    let bands = cases(
        34,
        (-130i64..=130).flat_map(|offset| {
            (1..521).flat_map(move |cursor| {
                // Find the adjacent seam in content coordinates, including negative rows.
                let seam = |y: i64| offset + (y - offset).div_euclid(128) * 128;
                let next = (seam(cursor) + 128).min(521);
                let prev = seam(cursor - 1).max(0);
                if let Some(plan) = host {
                    assert_eq!(
                        (plan.band)(cursor as isize, 521, offset as isize, 0) as i64,
                        next
                    );
                    assert_eq!(
                        (plan.band)(cursor as isize, 0, offset as isize, 1) as i64,
                        prev
                    );
                }
                [
                    [cursor, 521, offset, 0, 0, next],
                    [cursor, 0, offset, 1, 0, prev],
                ]
            })
        }),
    );
    guest::compare(
        "scroll",
        [deltas, cases(33, axes.into_iter()), bands].into_iter(),
    );
}
