//! Keep the renderer switch in its own test binary, as in drawn_both_ways.
use inuit_abi::{ActionReport, OK, RenderReport, RenderRequest, inuit_action_at, inuit_render};
use inuit_core::{Kind, read_view_ir, scratch::Scratch};
use inuit_crepus::{lower_for_inuit, lower_snapshot};
use inuit_inaug::{Way, choose};
use serde_json::{Value, json};

#[test]
fn locals_follow_each_frame_through_the_guest_interface() {
    let source = r#"$: default title = "Guest"
for group in {groups}
  $: let heading = group.name.trim.upper
  for row in {group.rows}
    $: let state = row.state
    match {state}
      ready =>
        $: let title = heading
        button #pick w-full h-10 @click="pick:{title}"
          "{title}"
      _ =>
        $: let title = state
        button #pick w-full h-10 @click="pick:{title}"
          "{title}"
span "{title}"
"#;
    // The pinned evaluator expands loops in display snapshots. Give it the
    // same declarations, arm bodies and expressions without the controls.
    let display = source.replace(r#"button #pick w-full h-10 @click="pick:{title}""#, "span");
    let ir = lower_for_inuit(source).unwrap();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let mut arena = vec![0; 1024 * 1024];
    let mut pixels = vec![0; 160 * 120 * 4];
    for (data, expected) in [
        (json!({"groups":[{"name":" east ","rows":[{"state":"ready"}]}]}), ["EAST", "Guest"]),
        (json!({"title":"Home","groups":[{"name":"west","rows":[{"state":"wait"}]}]}), ["wait", "Home"]),
        (json!({"title":"Home","groups":[{"name":" west ","rows":[{"state":"ready"}]}]}), ["WEST", "Home"]),
    ] {
        choose(Way::Rust);
        let snapshot = lower_snapshot(&display, &data).unwrap();
        let reference = read_view_ir(snapshot.as_bytes(), None, 1., &mut Scratch::new(&mut arena)).unwrap();
        let labels: Vec<_> = reference.nodes.iter().filter(|n| n.kind == Kind::Text).map(|n| n.text).collect();
        // Siblings are grouped before descendants in the reader's storage.
        assert_eq!(labels, [expected[1], expected[0]]);
        let data = data.to_string();
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 160., 120., 1.).unwrap();
        let labels: Vec<_> = frame.screen.nodes.iter().filter(|n| n.kind == Kind::Text).map(|n| n.text).collect();
        assert_eq!(labels, [expected[1], expected[0]]);
        let tap = inuit::tap_line(&frame, 12., 12., Value::Null);
        assert_eq!(tap["event"], format!("pick:{}", expected[0]));
        let software = inuit::software(&frame);

        choose(Way::Inauguration);
        let guest = read_view_ir(ir.as_bytes(), Some(data.as_bytes()), 1., &mut Scratch::new(&mut arena)).unwrap();
        assert_eq!(guest, frame.screen);
        let request = RenderRequest {
            view_ir: ir.as_ptr(), view_ir_len: ir.len() as u32,
            context: data.as_ptr(), context_len: data.len() as u32,
            width: 160., height: 120., scale: 1.,
            font: font.as_ptr(), font_len: font.len() as u32, font_index: 0,
            scratch: arena.as_mut_ptr(), scratch_len: arena.len() as u32,
            pixels: pixels.as_mut_ptr(), stride: 160 * 4,
        };
        // SAFETY: the font, documents and separate output buffers outlive both calls.
        assert_eq!(unsafe { inuit_render(&request, &mut RenderReport::default()) }, OK);
        assert_eq!(pixels, software);
        let mut action = ActionReport::default();
        // SAFETY: the request still owns valid ranges and the point is separate.
        assert_eq!(unsafe { inuit_action_at(&request, &mut action, &[12., 12.]) }, OK);
        assert_eq!(action.handled, 1);
        for (field, offset, len) in [
            ("key", action.key_offset, action.key_len),
            ("path", action.path_offset, action.path_len),
            ("event", action.action_offset, action.action_len),
        ] {
            assert_eq!(&arena[offset as usize..(offset + len) as usize], tap[field].as_str().unwrap().as_bytes());
        }
    }
}
