use super::*;

#[cfg(target_os = "macos")]
#[test]
fn mac_header_matches_every_field() {
    use std::io::Write;
    use std::mem::{align_of, offset_of, size_of, size_of_val};
    use std::process::{Command, Stdio};

    let mut cc = Command::new("cc")
        .args(["-std=c11", "-fsyntax-only", "-Iinclude", "-xc", "-"])
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut source = cc.stdin.take().unwrap();
    writeln!(source, "#include <inuit_host.h>").unwrap();
    macro_rules! layout {
        ($ty:ident, $($field:ident),+) => {{
            let name = concat!("InuitHost", stringify!($ty));
            writeln!(source, "_Static_assert(sizeof({name}) == {}, \"size\");", size_of::<$ty>()).unwrap();
            writeln!(source, "_Static_assert(_Alignof({name}) == {}, \"alignment\");", align_of::<$ty>()).unwrap();
            let value = $ty::default();
            $(
                let field = stringify!($field);
                writeln!(source, "_Static_assert(offsetof({name}, {field}) == {}, \"offset\");", offset_of!($ty, $field)).unwrap();
                writeln!(source, "_Static_assert(sizeof((({name}*)0)->{field}) == {}, \"field size\");", size_of_val(&value.$field)).unwrap();
            )+
        }};
    }
    layout!(Bytes, data, len);
    layout!(Font, bytes, index);
    layout!(Buffer, data, capacity);
    layout!(
        Request, version, kind, screen, context, folder, fonts, width, height, scale, png, tree,
        message
    );
    layout!(Report, code, png_len, tree_len, message_len);
    layout!(ReplayRequest, frame, steps, events);
    layout!(ReplayReport, frame, events_len);
    drop(source);
    assert!(cc.wait().unwrap().success());
}

fn input(bytes: &'static [u8]) -> Bytes {
    Bytes {
        data: bytes.as_ptr(),
        len: bytes.len(),
    }
}

fn keycap() -> Request {
    let mut r = Request {
        version: 1,
        kind: 1,
        screen: input(include_bytes!("../../../examples/keycap/keycap.v7.json")),
        context: input(br#"{"selected":true,"title":"Tab"}"#),
        width: 64.0,
        height: 24.0,
        scale: 1.0,
        ..Request::default()
    };
    r.fonts[0].bytes = input(include_bytes!("../../../examples/fonts/Geist-Regular.ttf"));
    r
}

#[test]
fn a_long_label_draws_through_the_host_interface() {
    let mut r = keycap();
    r.screen = input(br#"{"version":7,"root":[{"kind":"text","bind":"title"}]}"#);
    let title = "x".repeat(10_000);
    let context = format!(r#"{{"title":"{title}"}}"#);
    r.context = Bytes { data: context.as_ptr(), len: context.len() };
    let mut out = Report::default();
    // The context and both output buffers stay live until the final call.
    assert_eq!(unsafe { inuit_host_render(&r, &mut out) }, NO_ROOM);
    let mut png = vec![0; out.png_len];
    let mut tree = vec![0; out.tree_len];
    r.png = Buffer { data: png.as_mut_ptr(), capacity: png.len() };
    r.tree = Buffer { data: tree.as_mut_ptr(), capacity: tree.len() };
    assert_eq!(unsafe { inuit_host_render(&r, &mut out) }, 0);
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(std::str::from_utf8(&tree).unwrap().contains(&title));
}

#[test]
fn one_byte_short_writes_neither_output_and_exact_retry_fits() {
    let mut r = keycap();
    let mut out = Report::default();
    // All buffers live until the last call and have separate storage.
    assert_eq!(unsafe { inuit_host_render(&r, &mut out) }, NO_ROOM);
    let sizes = (out.png_len, out.tree_len);
    assert!(sizes.0 > 8 && sizes.1 > 1);
    let mut png = vec![0xaa; sizes.0 + 1];
    let mut tree = vec![0xbb; sizes.1 + 1];
    r.png = Buffer {
        data: png.as_mut_ptr(),
        capacity: sizes.0 - 1,
    };
    r.tree = Buffer {
        data: tree.as_mut_ptr(),
        capacity: sizes.1,
    };
    assert_eq!(unsafe { inuit_host_render(&r, &mut out) }, NO_ROOM);
    assert_eq!((out.png_len, out.tree_len), sizes);
    assert!(png.iter().all(|&x| x == 0xaa) && tree.iter().all(|&x| x == 0xbb));
    r.png.capacity += 1;
    assert_eq!(unsafe { inuit_host_render(&r, &mut out) }, 0);
    assert_eq!(
        (out.png_len, out.tree_len, out.message_len),
        (sizes.0, sizes.1, 0)
    );
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(tree[sizes.1 - 1], b'\n');
    serde_json::from_slice::<serde_json::Value>(&tree[..sizes.1]).unwrap();
    assert_eq!((png[sizes.0], tree[sizes.1]), (0xaa, 0xbb));
}

#[test]
fn refusals_report_full_length_but_only_write_what_fits() {
    let mut r = keycap();
    let mut message = [0xaa; 5];
    r.message = Buffer {
        data: message.as_mut_ptr(),
        capacity: 4,
    };
    let mut out = Report::default();
    r.version = 2;
    // Inputs are static, and message has a fifth byte beyond the lent range.
    assert_eq!(unsafe { inuit_host_render(&r, &mut out) }, INVALID);
    assert_eq!(out.code, INVALID);
    assert_eq!(out.message_len, "unsupported host version".len());
    assert_eq!(&message, b"unsu\xaa");
    r.version = 1;
    r.context = input(b"[]");
    assert_eq!(unsafe { inuit_host_render(&r, &mut out) }, INVALID);
    assert_eq!(&message, b"cont\xaa");
}

#[test]
fn a_tap_focuses_the_field_and_short_events_publish_nothing() {
    let mut r = ReplayRequest {
        frame: keycap(),
        steps: input(br#"[{"x":10,"y":10},{"type":"tap"},{"press":"backspace"}]"#),
        ..ReplayRequest::default()
    };
    r.frame.kind = 0;
    r.frame.screen = input(b"div\n  input #search bind=query w-full h-6\n");
    r.frame.context = input(br#"{"query":""}"#);
    r.frame.scale = 2.;
    let mut out = ReplayReport::default();
    assert_eq!(unsafe { inuit_host_replay(&r, &mut out) }, NO_ROOM);
    let mut png = vec![0xaa; out.frame.png_len];
    let mut tree = vec![0xaa; out.frame.tree_len];
    let mut lines = vec![0xaa; out.events_len];
    r.frame.png = Buffer { data: png.as_mut_ptr(), capacity: png.len() };
    r.frame.tree = Buffer { data: tree.as_mut_ptr(), capacity: tree.len() };
    r.events = Buffer { data: lines.as_mut_ptr(), capacity: lines.len() - 1 };
    assert_eq!(unsafe { inuit_host_replay(&r, &mut out) }, NO_ROOM);
    assert_eq!(out.events_len, lines.len());
    assert!(png.iter().chain(&tree).chain(&lines).all(|&b| b == 0xaa));
    r.events.capacity += 1;
    assert_eq!(unsafe { inuit_host_replay(&r, &mut out) }, 0);
    let events: Vec<Value> = from_utf8(&lines).unwrap().lines()
        .map(|line| serde_json::from_str(line).unwrap()).collect();
    assert_eq!(events.len(), 3);
    assert_eq!(events[0]["type"], "tap");
    assert_eq!(events[1]["change"], "tap");
    assert_eq!(events[2]["change"], "ta");
    let tree: Value = serde_json::from_slice(&tree).unwrap();
    assert!(tree["elements"].as_array().unwrap().iter().any(|e| e["key"] == "search" && e["text"] == "ta"));
}

#[test]
fn invalid_steps_refuse_the_whole_replay() {
    let mut r = ReplayRequest { frame: keycap(), ..ReplayRequest::default() };
    let mut out = ReplayReport::default();
    for steps in [b"{}".as_slice(), br#"[{"x":0,"y":0},{"press":"unknown"}]"#,
        br#"[{"type":123}]"#, br#"[{"x":1e80,"y":0}]"#, br#"[{"press":"enter","type":"a"}]"#] {
        r.steps = input(steps);
        assert_eq!(unsafe { inuit_host_replay(&r, &mut out) }, INVALID);
        assert_eq!(out.frame.code, INVALID);
        assert!(out.frame.message_len > 0);
        assert_eq!((out.frame.png_len, out.frame.tree_len, out.events_len), (0, 0, 0));
    }
}
