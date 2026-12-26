use super::*;

#[test]
fn local_display_and_authority_select_only_the_matching_cookie() {
    assert_eq!(display(":4").unwrap(), (4, 0));
    assert_eq!(display("unix:4.2").unwrap(), (4, 2));
    for value in ["host:0", "localhost:10", ":1/2", ":1.", ":"] {
        assert!(display(value).is_err());
    }
    let record = b"\x01\0\0\x03box\0\x014\0\x12MIT-MAGIC-COOKIE-1\0\x100123456789abcdef";
    assert_eq!(cookie(record, b"box", b"5").unwrap(), None);
    assert_eq!(cookie(record, b"other", b"4").unwrap(), None);
    assert!(cookie(&record[..record.len() - 1], b"box", b"4").is_err());
    let mut wire = Vec::new();
    hello(&mut wire, cookie(record, b"box", b"4").unwrap()).unwrap();
    assert_eq!(&wire[..12], &[108, 0, 11, 0, 0, 0, 18, 0, 16, 0, 0, 0]);
    assert_eq!(&wire[12..32], b"MIT-MAGIC-COOKIE-1\0\0");
    assert_eq!(&wire[32..], b"0123456789abcdef");
}

fn reply() -> [u8; 124] {
    let mut data = [0; 124];
    data[..8].copy_from_slice(&[1, 0, 11, 0, 0, 0, 29, 0]);
    data[12] = 64;
    data[16] = 15;
    data[24..30].copy_from_slice(&[3, 0, 64, 0, 1, 1]);
    data[34..36].copy_from_slice(&[8, 255]);
    data[40..47].copy_from_slice(b"x11\0\x18\x20\x20");
    data[52] = 9;
    data[84] = 42;
    data[90..95].copy_from_slice(&[24, 1, 24, 0, 1]);
    data[100] = 42;
    data[104] = 4;
    data[110] = 255;
    data[113] = 255;
    data[116] = 255;
    data
}

#[test]
fn require_compatible_root_visual_format_and_complete_records() {
    assert_eq!(setup(&mut &reply()[..], 0).unwrap(), Setup { root: 9, window: 65, gc: 66, limit: 64, keys: [8, 255] });
    for offset in [0, 26, 30, 44, 45, 46, 84, 90, 92, 94, 104, 110, 113, 116] {
        let mut bad = reply();
        bad[offset] ^= if offset == 26 { 64 } else { 1 };
        assert!(setup(&mut &bad[..], 0).is_err(), "offset {offset}");
    }
    assert!(setup(&mut &reply()[..], 1).is_err());
    assert!(setup(&mut &reply()[..123], 0).is_err());
}

fn requests(mut wire: &[u8]) -> Vec<&[u8]> {
    let mut result = Vec::new();
    while !wire.is_empty() {
        let len = 4 * usize::from(half(wire, 2));
        assert!(len > 0);
        result.push(take(&mut wire, len).unwrap());
    }
    result
}

#[test]
fn register_delete_and_titles_before_mapping_then_accept_only_our_close() {
    let server = setup(&mut &reply()[..], 0).unwrap();
    let mut atoms = [0; 160];
    for (id, chunk) in (80..).zip(atoms[..128].chunks_exact_mut(32)) {
        chunk[0] = 1;
        chunk[8] = id;
    }
    atoms[128] = 1; // QueryExtension: XKEYBOARD absent
    let mut wire = Vec::new();
    let (close, xkb) = server.open(&mut &atoms[..], &mut wire, (300, 200), "Aé", false).unwrap();
    assert_eq!(xkb, None);
    let sent = requests(&wire);
    assert_eq!(sent.iter().map(|r| r[0]).collect::<Vec<_>>(), [16, 16, 16, 16, 98, 1, 55, 18, 18, 18, 101, 8]);
    assert_eq!(&sent[4][8..17], b"XKEYBOARD");
    assert_eq!(sent[10], [101, 0, 2, 0, 8, 248, 0, 0]);
    assert_eq!(&sent[1][8..], b"WM_DELETE_WINDOW");
    assert_eq!(word(sent[5], 32), 0x22807f);
    assert_eq!(word(sent[7], 24), 81);
    assert_eq!(&sent[8][24..], b"A\xe9\0\0");
    assert_eq!(&sent[9][24..], b"A\xc3\xa9\0");
    let mut msg = [0; 32];
    msg[..16].copy_from_slice(&[161, 32, 0, 0, 65, 0, 0, 0, 80, 0, 0, 0, 81, 0, 0, 0]);
    assert_eq!(event(&msg, &close), Event::Close);
    msg[12] = 82;
    assert_eq!(event(&msg, &close), Event::Ignore);
}

#[test]
fn rejecting_xkb_falls_back_to_core_but_declining_detectable_repeat_keeps_xkb() {
    let server = setup(&mut &reply()[..], 0).unwrap();
    for accepted in [false, true] {
        let mut replies = [[0u8; 32]; 7];
        for reply in &mut replies { reply[0] = 1; }
        replies[4][8..11].copy_from_slice(&[1, 148, 93]); // QueryExtension
        replies[5][1] = u8::from(accepted); // UseExtension
        // PerClientFlags reports no detectable repeat. Leave the next packet
        // unread if the server rejected the XKB version before that request.
        let mut input = replies.as_flattened();
        let mut wire = Vec::new();
        let (_, xkb) = server.open(&mut input, &mut wire, (1, 1), "probe", true).unwrap();
        let sent = requests(&wire);
        assert_ne!(word(sent.iter().find(|r| r[0] == 1).unwrap(), 32) & (1 << 14), 0);
        let mapping = sent[sent.len() - 2];
        if accepted {
            assert!(input.is_empty());
            assert_eq!(xkb, Some(Xkb { opcode: 148, event: 93, detectable_repeat: false }));
            assert_eq!(&sent[6][..4], &[148, 21, 7, 0]);
            assert_eq!(&sent[7][..2], &[148, 1]); // SelectEvents
            assert_eq!(&mapping[..2], &[148, 8]); // GetMap
        } else {
            assert_eq!(input.len(), 32);
            assert_eq!(xkb, None);
            assert_eq!(mapping[0], 101); // GetKeyboardMapping
        }
    }
}

#[test]
fn put_image_preserves_each_pixel_across_partial_rows_and_full_row_bands() {
    let mut server = setup(&mut &reply()[..], 0).unwrap();
    let pixels: Vec<u8> = (0..60).collect();
    for (limit, region) in [9, 11, 17, 64].into_iter().flat_map(|limit| {
        [[0, 0, 5, 3], [1, 1, 5, 3], [1, 0, 4, 3], [1, 0, 3, 3], [1, 2, 4, 3], [4, 2, 5, 3]].map(|region| (limit, region))
    }) {
        server.limit = limit;
        let mut wire = Vec::new();
        let mut source = pixels.clone();
        let mut out = io::BufWriter::new(&mut wire);
        server.present(&mut out, (5, 3), &source, region).unwrap();
        source.fill(0xff);
        // Inspect the transport without letting BufWriter's drop flush it.
        let (_, pending) = out.into_parts();
        assert!(pending.unwrap().is_empty());
        let uploaded = match (limit, region) {
            (17 | 64, [1, 1, 5, 3]) => [0, 1, 5, 3],
            (17 | 64, [1, 0, 4, 3]) => [0, 0, 5, 3],
            _ => region,
        };
        let [l, t, r, b] = uploaded.map(|v| v as usize);
        let mut image = [0xff; 60];
        let mut count = 0;
        for tile in requests(&wire) {
            assert!(tile.len() <= 4 * usize::from(limit));
            assert_eq!(&tile[..2], &[72, 2]);
            assert_eq!(tile[21], 24);
            let [w, h, x, y] = [12, 14, 16, 18].map(|pos| usize::from(half(tile, pos)));
            assert!(x >= l && y >= t && x + w <= r && y + h <= b);
            count += w * h;
            assert_eq!(tile.len(), 24 + 4 * w * h);
            for row in 0..h {
                let dest = 4 * ((y + row) * 5 + x);
                let src = 24 + 4 * row * w;
                image[dest..dest + 4 * w].copy_from_slice(&tile[src..src + 4 * w]);
            }
        }
        assert_eq!(count, (r - l) * (b - t));
        for y in t..b {
            let span = 4 * (y * 5 + l)..4 * (y * 5 + r);
            assert_eq!(image[span.clone()], pixels[span]);
        }
    }
    assert!(server.present(&mut Vec::new(), (5, 3), &pixels[..59], [0, 0, 5, 3]).is_err());
    assert!(server.present(&mut Vec::new(), (5, 3), &pixels, [1, 1, 6, 3]).is_err());
}

#[test]
fn keyboard_grabs_are_temporary_but_focus_changes_during_a_grab_are_not() {
    let close = Close { window: 1, protocols: 2, delete: 3 };
    let mut msg = [0; 32];
    msg[0] = 10;
    msg[4] = 1;
    for (mode, temporary) in [(0, false), (1, true), (2, true), (3, false)] {
        msg[8] = mode;
        assert_eq!(event(&msg, &close), Event::FocusOut { temporary });
    }
}

#[test]
fn core_events_keep_signed_coordinates_button_state_and_evdev_modifiers() {
    let close = Close { window: 1, protocols: 2, delete: 3 };
    let decode = |kind, detail, state: u16| {
        let mut msg = [0; 32];
        msg[0] = kind;
        msg[1] = detail;
        msg[8] = 1;
        msg[20..28].copy_from_slice(&[0, 4, 0, 3, 254, 255, 10, 0]);
        msg[28..30].copy_from_slice(&state.to_le_bytes());
        event(&msg, &close)
    };
    assert_eq!(decode(4, 1, 0), Event::Input(Input::PressDown(-2., 10.)));
    assert_eq!(decode(6, 0, 256), Event::Input(Input::Drag(-2., 10.)));
    assert_eq!(decode(5, 1, 256), Event::Input(Input::PressUp(-2., 10.)));
    assert_eq!(decode(8, 0, 0), Event::Input(Input::Hover(None)));
    for (button, dx, dy) in [(4, 0., -16.), (5, 0., 16.), (6, -16., 0.), (7, 16., 0.)] {
        assert_eq!(decode(4, button, 0), Event::Input(Input::Scroll { x: -2., y: 10., dx, dy }));
        assert_eq!(decode(5, button, 0), Event::Ignore);
    }
    assert_eq!(decode(2, 38, 5), Event::Key(30, true, 5));
    assert_eq!(decode(3, 38, 5), Event::Key(30, false, 5));
    assert_eq!(decode(12, 0, 0), Event::Expose);
    assert_eq!(decode(22, 0, 0), Event::Resize(1024, 768));
}
