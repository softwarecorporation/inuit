//! Exercise the guest's private layout reader as well as its public render and tap calls.
extern crate std;

use super::*;
use inuit_core::{Kind, tree::Axis};
use std::{path::Path, vec};

#[test]
fn live_sections_match_the_host_across_the_breakpoint() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../inuit/tests/crepus/rows.inui");
    let ir = inuit_crepus::lower_for_inuit_at(&path).unwrap();
    let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
    let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
    let mut scratch = vec![0; 4 * 1024 * 1024];
    for scale in [1., 2.] {
        for width in [639., 640.] {
            let height = 320.;
            let stride = (width * scale) as u32 * 4;
            let mut pixels = vec![0; stride as usize * (height * scale) as usize];
            let mut previous = None;
            for (data, title, label, event, count) in [
                (
                    r#"{"heading":"Today","rows":[{"id":"a","name":"Apple"}]}"#,
                    "Today",
                    "Apple",
                    "choose:a",
                    1,
                ),
                (
                    r#"{"heading":"Later","rows":[{"id":"b","name":"Pear"},{"id":"a","name":"Apple"}]}"#,
                    "Later",
                    "Pear",
                    "choose:b",
                    2,
                ),
            ] {
                let frame = host
                    .frame(ir.as_bytes(), data.as_bytes(), width, height, scale)
                    .unwrap();
                let nodes = frame.screen.nodes;
                let axis = if width == 640. {
                    Axis::Row
                } else {
                    Axis::Column
                };
                let heading = nodes.iter().find(|n| n.text == title).unwrap();
                let parent = &nodes[heading.parent as usize];
                assert_eq!((parent.kind, parent.axis), (Kind::Stack, axis));
                assert_eq!(
                    nodes.iter().filter(|n| n.kind == Kind::ListItem).count(),
                    count
                );
                let mut wrappers = 0;
                for scroll in nodes.iter().filter(|n| n.kind == Kind::Scroll) {
                    let stack = &nodes[scroll.first_child as usize];
                    assert_eq!((stack.kind, stack.axis), (Kind::Stack, axis));
                    wrappers += 1;
                }
                assert_eq!(wrappers, 2);
                let mut req = RenderRequest {
                    view_ir: ir.as_ptr(),
                    view_ir_len: ir.len() as u32,
                    context: data.as_ptr(),
                    context_len: data.len() as u32,
                    width,
                    height,
                    scale,
                    font: font.as_ptr(),
                    font_len: font.len() as u32,
                    font_index: 0,
                    scratch: scratch.as_mut_ptr(),
                    scratch_len: 64,
                    pixels: pixels.as_mut_ptr(),
                    stride,
                };
                let mut report = RenderReport::default();
                // SAFETY: all input and output buffers stay live and disjoint for each call.
                assert_eq!(unsafe { inuit_render(&req, &mut report) }, NO_ROOM);
                assert!(report.needed > req.scratch_len);
                req.scratch_len = scratch.len() as u32;
                // SAFETY: the retry lends the full allocation from the same pointer.
                assert_eq!(unsafe { inuit_render(&req, &mut report) }, OK);
                let expected = inuit::software(&frame);
                assert!(pixels == expected, "{width}@{scale}: {event}");
                assert!(
                    previous.as_ref() != Some(&expected),
                    "data change at {width}@{scale}"
                );
                previous = Some(expected);
                with_layout(&req, &mut report, |_, screen, layout, _, _| {
                    assert_eq!(screen.nodes, nodes);
                    assert_eq!(layout.nodes, frame.layout.nodes);
                    Ok(())
                })
                .unwrap();
                let list = nodes.iter().find(|n| n.kind == Kind::List).unwrap();
                let row = &nodes[list.first_child as usize];
                assert_eq!(row.kind, Kind::ListItem);
                let button = row.first_child as usize;
                assert_eq!(nodes[button].kind, Kind::Button);
                assert_eq!(nodes[nodes[button].first_child as usize].text, label);
                let rect = frame.layout.nodes[button].rect;
                let point = [rect.x + rect.w / 2., rect.y + rect.h / 2.];
                let tap = inuit::tap_line(&frame, point[0], point[1], serde_json::Value::Null);
                assert_eq!(tap["event"], event);
                let mut action = ActionReport::default();
                // SAFETY: point and report are disjoint from the buffers above.
                assert_eq!(unsafe { inuit_action_at(&req, &mut action, &point) }, OK);
                assert_eq!(action.handled, 1);
                for (key, offset, len) in [
                    ("event", action.action_offset, action.action_len),
                    ("path", action.path_offset, action.path_len),
                    ("key", action.key_offset, action.key_len),
                ] {
                    let bytes = &scratch[offset as usize..(offset + len) as usize];
                    assert_eq!(bytes, tap[key].as_str().unwrap().as_bytes());
                }
            }
        }
    }
}
