//! Move two stacks between the heading and the licence to keep the node count fixed.
use inuit::{FrameError, Host};
use inuit_abi::{NO_ROOM, OK, RenderReport, RenderRequest, inuit_render};

const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
const ROOM: usize = 4 * 1024 * 1024;
const WIDTH: usize = 412;
const HEIGHT: usize = 2400;

fn about(nested: bool) -> String {
    let title = "button @click=\"toggle\"\n  span \"About\"";
    let body = "span text-[11px] \"{licence}\"";
    let wrap = |part: &str| format!("div\n  div\n    {}", part.replace('\n', "\n    "));
    let (title, body) = if nested {
        (title.into(), wrap(body))
    } else {
        (wrap(title), body.into())
    };
    inuit_crepus::lower_for_inuit(&format!(
        "{title}\n{body}\nbutton @click=\"close\"\n  span \"Close\"\n"
    ))
    .unwrap()
}

fn context(text: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"licence":text})).unwrap()
}

fn guest(ir: &str, data: &[u8], room: usize) -> (RenderReport, Vec<u8>) {
    let mut scratch = vec![0; room];
    let mut pixels = vec![0; WIDTH * HEIGHT * 4];
    let request = RenderRequest {
        view_ir: ir.as_ptr(),
        view_ir_len: ir.len() as u32,
        context: data.as_ptr(),
        context_len: data.len() as u32,
        width: WIDTH as f32,
        height: HEIGHT as f32,
        scale: 1.,
        font: FONT.as_ptr(),
        font_len: FONT.len() as u32,
        font_index: 0,
        scratch: scratch.as_mut_ptr(),
        scratch_len: room as u32,
        pixels: pixels.as_mut_ptr(),
        stride: WIDTH as u32 * 4,
    };
    let mut report = RenderReport::default();
    // SAFETY: the separate buffers above stay alive for the call.
    let code = unsafe { inuit_render(&request, &mut report) };
    assert_eq!(code, report.code);
    (report, pixels)
}

// Use a fresh host each time: a cached line or atlas page costs less than a cold draw.
fn minimum(mut fits: impl FnMut(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, ROOM);
    assert!(fits(high));
    while high - low > 1 {
        let mid = (low + high) / 2;
        if fits(mid) {
            high = mid;
        } else {
            low = mid;
        }
    }
    high
}

#[test]
fn two_stacks_do_not_charge_for_the_licences_again() {
    let text = concat!(
        include_str!("../../../LICENSE"),
        "\n",
        include_str!("../../../examples/fonts/OFL.txt")
    );
    let data = context(text);
    let [root, nested] = [false, true].map(|nested| {
        let ir = about(nested);
        let mut host = Host::new(FONT.to_vec(), 0).unwrap();
        let frame = host
            .frame(ir.as_bytes(), &data, WIDTH as f32, HEIGHT as f32, 1.)
            .unwrap();
        let index = frame
            .screen
            .nodes
            .iter()
            .position(|n| n.text == text)
            .unwrap();
        let mut parent = frame.screen.nodes[index].parent;
        if nested {
            for _ in 0..2 {
                assert_ne!(parent, 0);
                parent = frame.screen.nodes[parent as usize].parent;
            }
        }
        assert_eq!(parent, 0);
        assert!(frame.warnings().is_empty());
        let laid = frame.layout.nodes[index].text.unwrap();
        eprintln!(
            "nested {nested}: {} lines, {} glyphs",
            laid.lines,
            laid.glyphs.len()
        );
        assert!(laid.glyphs.len() > 4000);
        let pixels = inuit::software(&frame);
        let (report, guest_pixels) = guest(&ir, &data, ROOM);
        assert_eq!(
            (report.code, report.warnings),
            (OK, 0),
            "needed {}",
            report.needed
        );
        assert!(report.records > 4000);
        let host_room = minimum(|room| {
            let mut host = Host::with_room(FONT.to_vec(), 0, room).unwrap();
            host.frame(ir.as_bytes(), &data, WIDTH as f32, HEIGHT as f32, 1.)
                .is_ok()
        });
        let guest_room = minimum(|room| guest(&ir, &data, room).0.code == OK);
        eprintln!("nested {nested}: host {host_room}, guest {guest_room}");
        let (short, untouched) = guest(&ir, &data, guest_room - 1);
        assert_eq!((short.code, short.needed as usize), (NO_ROOM, guest_room));
        assert!(untouched.iter().all(|&b| b == 0));
        (pixels, guest_pixels, host_room, guest_room)
    });
    assert!(root.0 == nested.0, "host pixels changed");
    assert!(root.1 == nested.1, "guest pixels changed");
    assert!(nested.2 <= root.2, "host arena grew");
    assert!(nested.3 <= root.3, "guest arena grew");
}

#[test]
fn an_oversize_licence_fails_instead_of_drawing_a_partial_frame() {
    let ir = about(true);
    let data = context(&include_str!("../../../examples/fonts/OFL.txt").repeat(24));
    let mut host = Host::new(FONT.to_vec(), 0).unwrap();
    let error = host
        .frame(ir.as_bytes(), &data, WIDTH as f32, HEIGHT as f32, 1.)
        .err()
        .unwrap();
    eprintln!("{error}");
    assert!(matches!(error, FrameError::Full(full) if full.needed > ROOM));
}
