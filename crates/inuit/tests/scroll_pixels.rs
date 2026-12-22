//! The 320-row scroll in docs/design/pictures.md with bundled Geist.
//! cargo test --release -p inuit --test scroll_pixels -- --ignored --nocapture
use inuit_scene::DrawRecord;
use inuit_soft::{ScrollCache, ScrollWork, Target, repaint};
use inuit_window::Frames;
use serde_json::{Value, json};
use std::time::Instant;

enum Painter<'a> {
    Bands(ScrollCache<'a>),
    Damage(Target<'a>, Vec<DrawRecord>),
}

#[test]
#[ignore = "release timing probe; compares every frame with fresh software"]
fn companion_scroll() {
    let ir = inuit_crepus::lower_for_inuit(include_str!("../../../examples/companion/CompanionScreen.inui")).unwrap();
    let host = || {
        inuit::Host::with_room(include_bytes!("../../../examples/fonts/Geist-Regular.ttf").to_vec(), 0, 32 << 20)
            .unwrap()
    };
    let mut list: Value = serde_json::from_str(include_str!("../../../examples/companion/context.json")).unwrap();
    let items = list["items"].as_array().unwrap();
    list["items"] = (0..320)
        .map(|i| {
            let mut item = items[i % items.len()].clone();
            item["id"] = json!(i);
            item
        })
        .collect();
    let pair = [400, 412].map(|y| {
        list["inuit"] = json!({"scroll":{"screen/#0": y}});
        list.to_string()
    });
    let mut reference = host();
    let expected = pair
        .each_ref()
        .map(|data| inuit::software(&reference.frame(ir.as_bytes(), data.as_bytes(), 390., 844., 2.).unwrap()));
    assert!(expected[0] != expected[1]);
    for reuse in [false, true] {
        let mut live = inuit::ScreenFrames::from_ir(host(), ir.as_bytes().to_vec(), pair[0].as_bytes()).unwrap();
        let handle = live.handle();
        let mut pixels = vec![0; 780 * 1688 * 4];
        let target = Target { pixels: &mut pixels, width: 780, height: 1688, stride: 3120 };
        let mut history = vec![DrawRecord::fill([0.; 4], [0.; 4], 0); 512];
        let mut painter = if reuse {
            Painter::Bands(ScrollCache::new(target, &mut history).unwrap())
        } else {
            history.clear();
            Painter::Damage(target, history)
        };
        let mut marks = Vec::new();
        let mut frame = Vec::new();
        let mut paint = Vec::new();
        for i in 0..72 {
            let side = i % 2;
            let start = Instant::now();
            handle.set_data(pair[side].as_bytes()).unwrap();
            live.frame(390., 844., 2., &[], &mut |source| {
                let ready = Instant::now();
                let pages = &(source.masks, source.pictures);
                let changed = marks != source.marks;
                let (work, actual) = match &mut painter {
                    Painter::Bands(cache) => {
                        if changed {
                            cache.invalidate();
                        }
                        (
                            cache.repaint(source.records, pages, [0., [-800., -824.][side]], 1, &mut []).unwrap(),
                            cache.pixels(),
                        )
                    }
                    Painter::Damage(target, old) => {
                        let repainted =
                            repaint((i != 0 && !changed).then_some(old.as_slice()), source.records, pages, target);
                        old.clear();
                        old.extend_from_slice(source.records);
                        (ScrollWork { repainted, ..Default::default() }, &*target.pixels)
                    }
                };
                let end = Instant::now();
                if i == 0 || i == 11 {
                    println!("reuse={reuse} i={i} records={} {work:?} paint={:?}", source.records.len(), end - ready);
                }
                if i >= 10 {
                    assert!(!changed);
                    if reuse {
                        assert!(work.copied > 0);
                    }
                    if side == 1 {
                        frame.push(end - start);
                        paint.push(end - ready);
                    }
                }
                marks.clear();
                marks.extend_from_slice(source.marks);
                assert!(actual == expected[side], "frame {i}, reuse={reuse}");
            })
            .unwrap();
        }
        frame.sort();
        paint.sort();
        assert_eq!(frame.len(), 31);
        println!("reuse={reuse} median frame {:?} paint {:?}", frame[15], paint[15]);
    }
}
