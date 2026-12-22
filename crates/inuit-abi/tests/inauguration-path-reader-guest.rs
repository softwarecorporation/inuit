//! Compare the same command words and rejection codes on both host paths
//! and in the freestanding object. `choose` is process-wide.
#[path = "common/guest.rs"]
mod guest;

use inuit_inaug::{PathCommand as C, PathReadError::*, Way, choose, path_mask, path_read};
use inuit_scene::path::{Paint, rasterize};

#[test]
fn command_words_limits_and_device_scale() {
    let linked = path_mask(&[], [0; 5], &mut [], &mut []).is_some();
    if option_env!("INUIT_INAUGURATION") == Some("required") {
        assert!(linked);
    }
    let mut file = b"INUITCG1".to_vec();
    file.extend(28u32.to_le_bytes());
    file.extend(0u32.to_le_bytes());
    let mut cases = 0u32;
    let mut check = |text: &[u8], room: usize, expected: Result<&[C], _>| {
        let status = match expected {
            Ok(commands) => commands.len() as i64,
            Err(Invalid) => -1,
            Err(CommandsFull) => -2,
            Err(WorkLimit) => -3,
        };
        let guard = C::move_to(-99, 87);
        for way in [Way::Rust, Way::Built] {
            choose(way);
            let mut out = vec![guard; room + 2];
            let result = path_read(text, &mut out[1..1 + room]);
            assert_eq!(result, expected.map(<[C]>::len), "{way:?} case {cases}");
            assert_eq!(out[0], guard);
            assert_eq!(out[room + 1], guard);
            if let Ok(commands) = expected {
                assert_eq!(&out[1..1 + commands.len()], commands);
                assert!(out[1 + commands.len()..].iter().all(|&cmd| cmd == guard));
            }
        }
        for n in [text.len() as i64, room as i64, status] {
            file.extend(n.to_le_bytes());
        }
        file.extend(text);
        for command in expected.unwrap_or_default() {
            for word in command.words() {
                file.extend(word.to_le_bytes());
            }
        }
        cases += 1;
    };
    let triangle = b"M 0 0 L 12 0 L 0 12 Z";
    check(
        triangle,
        5,
        Ok(&[
            C::move_to(0, 0),
            C::line_to(48, 0),
            C::line_to(0, 48),
            C::close(),
        ]),
    );
    check(
        b"\tM -4096 4096\nQ 1 2 3 4 C -5 6 7 8 9 10 Z\rM -0 0000 ",
        5,
        Ok(&[
            C::move_to(-16384, 16384),
            C::quadratic_to([4, 8], [12, 16]),
            C::cubic_to([-20, 24], [28, 32], [36, 40]),
            C::close(),
            C::move_to(0, 0),
        ]),
    );
    for text in [
        "",
        " ",
        "path:v1:M 0 0",
        "M",
        "M 0",
        "M 0 -",
        "M0 0",
        "M 1.5 2",
        "M 0 0Z",
        "M 0 0 ZL 1 2",
        "M 0 0 Z L 1 2",
        "M 0 0 Z Z",
        "L 0 0",
        "M 0 0 q 0 1 2 3",
        "M 0 Q",
        "M 0 0 C 1 2 3 4 5",
        "M 0 4097",
        "M -4097 0",
        "M +1 0",
        "M 0 99999999999999999999",
        "M 0 0\0",
        "M 0 0 π",
    ] {
        check(text.as_bytes(), 4, Err(Invalid));
    }
    check(b"M 0 \xff", 1, Err(Invalid));
    check(b"M0 0", 0, Err(Invalid));
    check(b"M 0 0", 0, Err(CommandsFull));
    check(triangle, 3, Err(CommandsFull));
    check(&b"M 0 0 ".repeat(4096), 4096, Ok(&[C::move_to(0, 0); 4096]));
    check(&b"M 0 0 ".repeat(4097), 4096, Err(WorkLimit));
    let mut limit = b"M 0 0".to_vec();
    limit.resize(131072, b' ');
    check(&limit, 1, Ok(&[C::move_to(0, 0)]));
    limit.push(b' ');
    check(&limit, 1, Err(WorkLimit));
    for x in -64..=64 {
        let text = format!("M {x} 0 L {} {}", x + 1, -x);
        check(
            text.as_bytes(),
            2,
            Ok(&[C::move_to(4 * x, 0), C::line_to(4 * (x + 1), -4 * x)]),
        );
    }
    file[12..16].copy_from_slice(&cases.to_le_bytes());
    println!("{cases} reader cases; native path linked: {linked}");
    guest::compare("path", [file, scale_cases()].into_iter());

    for way in [Way::Rust, Way::Built] {
        choose(way);
        let mut out = [C::close(); 4];
        let count = path_read(triangle, &mut out).unwrap();
        for cmd in &mut out[..count] {
            *cmd = cmd.scaled(2.0).unwrap();
        }
        let mut pixels = [0; 24 * 24];
        rasterize(
            &out[..count],
            Paint::NonZero,
            [0, 0, 24, 24],
            0,
            0xffffffff,
            &mut [[0; 4]; 3],
            &mut pixels,
        )
        .unwrap();
        for (i, coverage) in pixels.into_iter().enumerate() {
            assert_eq!(
                coverage,
                match i / 24 + i % 24 {
                    0..=22 => 255,
                    23 => 64,
                    _ => 0,
                }
            );
        }
    }
    choose(Way::Built);
}

fn scale_cases() -> Vec<u8> {
    let mut file = b"INUITCG1".to_vec();
    file.extend(29u32.to_le_bytes());
    file.extend(0u32.to_le_bytes());
    let mut cases = 0u32;
    let mut check = |cmd: C, scale: f32| {
        choose(Way::Rust);
        let expected = cmd.scaled(scale);
        choose(Way::Built);
        assert_eq!(
            cmd.scaled(scale),
            expected,
            "case {cases}: {cmd:?} × {scale}"
        );
        file.extend(f64::from(scale).to_bits().to_le_bytes());
        for word in cmd
            .words()
            .into_iter()
            .chain([i64::from(expected.is_ok())])
            .chain(expected.unwrap_or(C::close()).words())
        {
            file.extend(word.to_le_bytes());
        }
        cases += 1;
        expected
    };
    assert_eq!(
        check(C::move_to(-8192, 8192), 2.0),
        Ok(C::move_to(-16384, 16384))
    );
    let curve = C::cubic_to([-1, 1], [-2, 2], [-3, 3]);
    assert_eq!(
        check(curve, 1.25),
        Ok(C::cubic_to([-1, 1], [-3, 3], [-4, 4]))
    );
    assert_eq!(check(C::line_to(-4, 4), 1.125), Ok(C::line_to(-5, 5)));
    assert_eq!(
        check(C::move_to(-1, 1), 0.5f32.next_down()),
        Ok(C::move_to(0, 0))
    );
    let edge = C::move_to(-16384, 16384);
    assert_eq!(check(edge, 1.0 + 0.25 / 16384.0), Ok(edge));
    assert_eq!(check(edge, 1.0 + 0.5 / 16384.0), Err(Invalid));
    assert_eq!(check(C::line_to(8193, 0), 2.0), Err(Invalid));
    assert_eq!(
        check(C::cubic_to([1, 2], [3, 4], [5, -16385]), 1.0),
        Err(Invalid)
    );
    let wide = C::move_to(i64::MIN, i64::MAX);
    assert_eq!(check(wide, f32::MAX), Err(Invalid));
    assert_eq!(check(wide, f32::from_bits(1)), Ok(C::move_to(0, 0)));
    assert_eq!(check(wide, 2.0f32.powi(-64)), Ok(C::move_to(-1, 1)));
    assert_eq!(check(C::close(), f32::MAX), Ok(C::close()));
    for scale in [0.0, -0.0, -0.5, f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert_eq!(check(C::close(), scale), Err(Invalid));
    }
    for x in (1..=16384).step_by(31) {
        let cmd = C::quadratic_to([-x, x], [x - 1, 1 - x]);
        let tie = (x / 2) as f32 + 0.5;
        let scale = tie / x as f32;
        for s in [scale.next_down(), scale, scale.next_up(), 1.3] {
            let _ = check(cmd, s);
        }
    }
    file[12..16].copy_from_slice(&cases.to_le_bytes());
    println!("{cases} scale cases");
    file
}
