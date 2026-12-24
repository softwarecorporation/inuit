//! Compare the linked and guest rasterizers to the Rust fallback on identical
//! inputs. `choose` is process-wide, so all comparisons run in one test.
#[path = "common/guest.rs"]
mod guest;

use inuit_inaug::{Way, choose};
use inuit_scene::path::{Command as C, Error, Paint::*, rasterize};
use inuit_soft::{Target, paint};

fn render(
    commands: &[C],
    window: [i32; 4],
    mode: i64,
    room: usize,
    bytes: usize,
) -> (i64, Vec<u8>, Vec<u8>) {
    let mut edges = vec![[-1; 4]; room + 2];
    let mut mask = vec![0xa5; bytes + 2];
    let mut frame = vec![0; 32 * 32 * 4];
    let style = match mode {
        -1 => EvenOdd,
        0 => NonZero,
        _ => Stroke {
            radius: mode as u16,
        },
    };
    let status = match rasterize(
        commands,
        style,
        window,
        0,
        0xff0000ff,
        &mut edges[1..=room],
        &mut mask[1..=bytes],
    ) {
        Ok((record, page)) => {
            assert_eq!(record.operation(), inuit_scene::op::BLIT);
            assert_eq!(page.pixels.len(), (window[2] * window[3]) as usize);
            paint(
                &[record],
                &[page],
                &[],
                &mut Target {
                    pixels: &mut frame,
                    stride: 128,
                    width: 32,
                    height: 32,
                },
            );
            0
        }
        Err(e) => {
            assert!(mask.iter().all(|&p| p == 0xa5));
            e as i64
        }
    };
    assert_eq!((edges[0], edges[room + 1]), ([-1; 4], [-1; 4]));
    assert_eq!((mask[0], mask[bytes + 1]), (0xa5, 0xa5));
    (status, mask[1..=bytes].to_vec(), frame)
}

#[test]
fn path_pixels_and_limits() {
    choose(Way::Built);
    let linked = inuit_inaug::path_mask(&[], [0; 5], &mut [], &mut []).is_some();
    if option_env!("INUIT_INAUGURATION") == Some("required") {
        assert!(linked, "required path rasterizer missing");
    }
    if !linked {
        println!("path.in not linked; checking Rust fixtures only on host");
    }
    let mut file = b"INUITCG1".to_vec();
    file.extend(27u32.to_le_bytes());
    file.extend(0u32.to_le_bytes());
    let mut count = 0u32;
    let mut check =
        |cmd: &[C], window: [i32; 4], mode: i64, room: usize, bytes: usize, status: i64| {
            choose(Way::Rust);
            assert_eq!(inuit_inaug::path_mask(&[], [0; 5], &mut [], &mut []), None);
            let expected = render(cmd, window, mode, room, bytes);
            assert_eq!(expected.0, status, "reference case {count}");
            choose(Way::Built);
            let actual = render(cmd, window, mode, room, bytes);
            assert_eq!(actual.0, status, "host case {count}: {cmd:?}");
            assert_eq!(actual.1, expected.1, "mask case {count}: {cmd:?}");
            assert_eq!(actual.2, expected.2, "frame case {count}");
            for n in window
                .map(i64::from)
                .into_iter()
                .chain([mode, cmd.len() as i64, room as i64, bytes as i64, status])
                .chain(cmd.iter().flat_map(|c| c.words()))
            {
                file.extend(n.to_le_bytes());
            }
            file.extend(&expected.1);
            count += 1;
            expected
        };
    let window = [0, 0, 12, 12];
    let square = [
        C::move_to(8, 8),
        C::line_to(40, 8),
        C::line_to(40, 40),
        C::line_to(8, 40),
        C::close(),
    ];
    let open = check(&square[..4], window, 4, 3, 144, 0);
    let closed = check(&square, window, 4, 4, 144, 0);
    assert_eq!((open.1[6 * 12 + 2], closed.1[6 * 12 + 2]), (0, 255));
    assert_eq!(open.1[12 + 1], 191); // Three quarter samples in the round start cap.
    // Both rows touch the stroke exactly at its radius. The same two
    // heights as fill boundaries include only the smaller coordinate.
    let seam = [C::move_to(-4, 0), C::line_to(8, 0)];
    let strip = [
        C::move_to(-4, -1),
        C::line_to(8, -1),
        C::line_to(8, 1),
        C::line_to(-4, 1),
    ];
    let column = [0, -2, 1, 4];
    assert_eq!(check(&seam, column, 1, 1, 4, 0).1, [0, 128, 128, 0]);
    for (a, b) in [(-8, 8), (8, -8)] {
        let vertical = [C::move_to(2, a), C::line_to(2, b)];
        assert_eq!(check(&vertical, column, 1, 1, 4, 0).1, [255; 4]);
    }
    // Empty rows must clear every byte of the crop, not the trailing room.
    let sparse = check(&seam, [0, -2, 2, 4], 1, 1, 9, 0);
    assert_eq!(sparse.1, [0, 0, 128, 128, 128, 128, 0, 0, 0xa5]);
    for mode in [-1, 0] {
        assert_eq!(check(&strip, column, mode, 4, 4, 0).1, [0, 128, 0, 0]);
    }
    let solid = check(&square[..4], window, 0, 4, 144, 0);
    let crop = check(&square, [4, 3, 5, 4], 0, 4, 21, 0);
    assert_eq!(&crop.1[..20], &[255; 20]);
    assert_eq!(crop.1[20], 0xa5);
    for y in 0..12 {
        for x in 0..12 {
            let at = 4 * (32 * y + x);
            if (4..9).contains(&x) && (3..7).contains(&y) {
                assert_eq!(&crop.2[at..at + 4], &[0, 0, 255, 255]);
            } else {
                assert_eq!(crop.2[at + 2], 0);
            }
            assert_eq!(
                solid.1[y * 12 + x],
                if (2..10).contains(&x) && (2..10).contains(&y) {
                    255
                } else {
                    0
                }
            );
        }
    }
    let mut nested = square.to_vec();
    nested.extend([
        C::move_to(16, 16),
        C::line_to(32, 16),
        C::line_to(32, 32),
        C::line_to(16, 32),
    ]);
    assert_eq!(check(&nested, window, 0, 8, 144, 0).1[78], 255);
    assert_eq!(check(&nested, window, -1, 8, 144, 0).1[78], 0);
    nested.swap(6, 8);
    assert_eq!(check(&nested, window, 0, 8, 144, 0).1[78], 0);
    // A straight Bézier and its closing chord enclose no area. Its stroke
    // must also match the line, including both round caps.
    let start = C::move_to(4, 4);
    for mode in [0, -1, 3] {
        let line = check(&[start, C::line_to(40, 16)], window, mode, 2, 144, 0);
        for curve in [
            C::quadratic_to([22, 10], [40, 16]),
            C::cubic_to([16, 8], [28, 12], [40, 16]),
        ] {
            let actual = check(&[start, curve], window, mode, 17, 144, 0);
            assert_eq!(actual.1, line.1, "{curve:?}, mode {mode}");
            assert_eq!(actual.2, line.2);
        }
    }
    let straight = [start, C::quadratic_to([22, 10], [40, 16])];
    check(&straight, window, 3, 15, 144, Error::EdgesFull as i64);
    check(&straight, window, 0, 16, 144, Error::EdgesFull as i64);
    // Even compressed chords count as 16 edges each, plus one for the window.
    let heavy_straight = straight.repeat(64);
    check(
        &heavy_straight,
        [0, 0, 128, 128],
        3,
        1024,
        16384,
        Error::WorkLimit as i64,
    );
    let point = [start, C::quadratic_to([4, 4], [4, 4])];
    let dot = [start, C::line_to(4, 4)];
    assert_eq!(
        check(&point, window, 3, 16, 144, 0),
        check(&dot, window, 3, 1, 144, 0)
    );
    // A control beyond the endpoint makes the stroke extend past the chord.
    let backtrack = [start, C::cubic_to([8, 4], [52, 4], [12, 4])];
    assert_eq!(check(&backtrack, window, 3, 16, 144, 0).1[12 + 5], 255);
    // The midpoint heights are 8.5 and 10.5 quarter pixels. Mirroring the
    // round stroke must reflect its coverage, even across negative crops.
    for cubic in [false, true] {
        let arch = |sign: i64, offset: i64, dir: i64| {
            let start = C::move_to(-16 * dir, offset);
            let end = [16 * dir, offset];
            let y = offset + sign * if cubic { 14 } else { 17 };
            let curve = if cubic {
                C::cubic_to([-8 * dir, y], [8 * dir, y], end)
            } else {
                C::quadratic_to([0, y], end)
            };
            [start, curve]
        };
        let crop = [-6, -6, 12, 12];
        for mode in [-1, 0, 3] {
            let base = check(&arch(1, 0, 1), crop, mode, 17, 144, 0).1;
            assert_eq!(base, check(&arch(1, 0, -1), crop, mode, 17, 144, 0).1);
            assert_eq!(
                base,
                check(&arch(1, -36, 1), [-6, -15, 12, 12], mode, 17, 144, 0).1
            );
            if mode > 0 {
                let mirrored = check(&arch(-1, 0, 1), crop, mode, 17, 144, 0).1;
                for (row, reflected) in base.chunks_exact(12).zip(mirrored.rchunks_exact(12)) {
                    assert_eq!(row, reflected);
                }
            }
        }
    }
    for scale in [1, 2] {
        let path = [
            C::move_to(-4 * scale, 12 * scale),
            C::quadratic_to([12 * scale, -8 * scale], [24 * scale, 12 * scale]),
            C::cubic_to(
                [48 * scale, 0],
                [36 * scale, 60 * scale],
                [4 * scale, 36 * scale],
            ),
            C::close(),
        ];
        for mode in [-1, 0, 2 * scale, 5 * scale] {
            for len in [3, 4] {
                let size = 12 * scale as i32;
                let full = check(
                    &path[..len],
                    [0, 0, size, size],
                    mode,
                    33,
                    (size * size) as usize,
                    0,
                );
                assert!(full.1.iter().any(|&v| v != 0 && v != 255));
                let part = check(&path[..len], [1, 2, 7, 9], mode, 33, 63, 0);
                for y in 0..9 {
                    let offset = (y + 2) * size as usize + 1;
                    assert_eq!(&part.1[y * 7..y * 7 + 7], &full.1[offset..offset + 7]);
                }
            }
        }
        check(&path, window, 2, 31, 144, Error::EdgesFull as i64);
    }
    check(&square, window, 0, 3, 144, 2);
    check(&square, window, 0, 4, 143, 3);
    check(&square, window, 16385, 4, 144, 1);
    check(&square, [0, 0, -1, 1], 0, 4, 1, 1);
    check(&square, [0, 0, 0, 1], 0, 4, 0, 0);
    check(&square, [4096, 0, 1, 1], 0, 4, 1, 1);
    check(&square, [-4096, -4096, 1, 1], 0, 4, 1, 0);
    check(&[C::line_to(1, 1)], window, 1, 1, 144, 1);
    check(&[C::move_to(i64::MIN, 0)], window, 1, 0, 144, 1);
    check(
        &[C::move_to(-16384, -16384), C::line_to(16384, 16384)],
        window,
        1,
        1,
        144,
        0,
    );
    check(&[C::move_to(8, 8), C::line_to(8, 8)], window, 3, 1, 144, 0);
    check(&[C::move_to(0, 0); 4096], window, 0, 0, 144, 0);
    check(&[C::move_to(0, 0); 4097], window, 0, 0, 144, 4);
    let mut heavy = vec![C::line_to(1, 1); 257];
    heavy[0] = C::move_to(0, 0);
    check(&heavy, [0, 0, 256, 256], 1, 256, 65536, 4);
    check(&[], window, 0, 0, 144, 0);
    // Exercise fractional control points, crossings and curves beyond the crop.
    let mut seed = 0x9152u32;
    let mut coord = || {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        i64::from(seed >> 25) - 48
    };
    for i in 0..128 {
        let path = [
            C::move_to(coord(), coord()),
            C::line_to(coord(), coord()),
            C::quadratic_to([coord(), coord()], [coord(), coord()]),
            C::cubic_to([coord(), coord()], [coord(), coord()], [coord(), coord()]),
            C::close(),
        ];
        check(
            &path[..4 + i % 2],
            [-2, -3, 8, 9],
            [-1, 0, 1, 7][i / 2 % 4],
            34,
            72,
            0,
        );
    }
    file[12..16].copy_from_slice(&count.to_le_bytes());
    println!("{count} host cases; native path linked: {linked}");
    guest::compare("path", std::iter::once(file));
}
