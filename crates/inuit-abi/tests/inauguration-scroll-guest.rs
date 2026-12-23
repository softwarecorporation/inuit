#[path = "common/guest.rs"]
mod guest;

fn cases<const N: usize>(kind: u32, rows: impl Iterator<Item = [i64; N]>) -> Vec<u8> {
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
        -f32::from_bits(1),
        -0.,
        0.,
        f32::MIN_POSITIVE,
        1f32.next_down(),
        1.,
        1f32.next_up(),
        127.25,
        4194304f32.next_down(),
        4194304.,
        4194304f32.next_up(),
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
    let mut clips = Vec::new();
    for x in [
        -4194304f32,
        -12.5,
        -0.,
        0.,
        0.25,
        0.5f32.next_down(),
        0.5,
        0.5f32.next_up(),
        4194303.5,
        4194304.,
    ] {
        for [dx, dy] in [[-7, 13], [0, -1], [1, 0]] {
            for w in [79., 79.5, 4194304., 4194305.] {
                for radius in [3., 8.5, 8.25, 4194305.] {
                    let old = [x, -9.5, w, 31.];
                    let next = [x + dx as f32, -9.5 + dy as f32, w, 31.];
                    let radii = [2., 4.5, 1., radius];
                    let valid = (x * 2.).fract() == 0.
                        && next[0].abs() <= 4194304.
                        && matches!(w, 79. | 4194304.)
                        && matches!(radius, 3. | 8.5);
                    for (shift, expected) in [(dy, valid), (dy + 1, false)] {
                        if let Some(plan) = host {
                            assert_eq!(plan.moving_clip(&old, &next, &radii, dx, shift), expected);
                        }
                        let mut row = [0i64; 9];
                        for (pair, word) in [old, next, radii]
                            .iter()
                            .flat_map(|v| v.chunks_exact(2))
                            .zip(&mut row)
                        {
                            *word = bits(pair[0]) | (bits(pair[1]) << 32);
                        }
                        row[6..].copy_from_slice(&[dx.into(), shift.into(), expected.into()]);
                        clips.push(row);
                    }
                }
            }
        }
    }
    guest::compare(
        "scroll",
        [
            deltas,
            cases(33, axes.into_iter()),
            bands,
            cases(37, clips.into_iter()),
        ]
        .into_iter(),
    );
}
