//! The 320-row companion trace from docs/benchmarks/renderers.md.
//! `--workload` and `--edited-workload` print the reference inputs on any platform.
//! On macOS, run without arguments for timings or `--capture DIR` for pictures.

fn workload() -> String {
    let context = include_str!("../../../examples/companion/context.json");
    let data: serde_json::Value = serde_json::from_str(context).unwrap();
    let items = data["items"].as_array().unwrap();
    let mut labels: Vec<_> = items.iter().map(|v| v["label"].as_str().unwrap()).collect();
    let mut tags: Vec<_> = items.iter().map(|v| v["tag"].as_str().unwrap()).collect();
    labels.extend([
        "Pine lookout", "Shelter above the lake", "Footbridge across the creek",
        "Field of bluebells", "Campsite by the dam", "West picnic area", "Map of the wetlands",
        "River walk to the station", "Wildflower loop", "Trail notes", "Rock pools",
        "Lower waterfall", "Coastal circuit",
    ]);
    tags.extend(["scenic_route", "trail_map"]);
    // Keep the original member order: the other programs consume these same bytes.
    let rows = (0..320).map(|id| {
        let label = serde_json::to_string(labels[id % labels.len()]).unwrap();
        let tag = serde_json::to_string(tags[id % tags.len()]).unwrap();
        format!(r#"{{"id":{id},"label":{label},"tag":{tag}}}"#)
    }).collect::<Vec<_>>();
    let (before, rest) = context.split_once(r#""items":["#).unwrap();
    let (_, after) = rest.split_once(']').unwrap();
    format!(r#"{before}"items":[{}]{after}"#, rows.join(","))
}

fn edited_workload(data: &str) -> String {
    // The label repeats. Insert in row 1 without reordering the JSON members.
    let row = r#"{"id":1,"label":"Ridge map""#;
    let at = data.find(row).expect("expected Ridge map in row 1") + row.len() - 1;
    let mut changed = data.to_owned();
    changed.insert(at, '!');
    changed
}

fn main() {
    let args: Vec<_> = std::env::args().skip(1).collect();
    match args.as_slice() {
        [flag] if flag == "--workload" => print!("{}", workload()),
        [flag] if flag == "--edited-workload" => print!("{}", edited_workload(&workload())),
        #[cfg(target_os = "macos")]
        [] => metal(None),
        #[cfg(target_os = "macos")]
        [flag, dir] if flag == "--capture" => metal(Some(dir.as_ref())),
        _ => panic!("use --workload or --edited-workload on any platform, or [--capture DIR] on macOS"),
    }
}

#[cfg(target_os = "macos")]
fn cpu_ns() -> u64 {
    let mut time = libc::timespec { tv_sec: 0, tv_nsec: 0 };
    // SAFETY: time is writable for the duration of the call.
    assert_eq!(unsafe { libc::clock_gettime(libc::CLOCK_PROCESS_CPUTIME_ID, &mut time) }, 0);
    time.tv_sec as u64 * 1_000_000_000 + time.tv_nsec as u64
}

#[cfg(target_os = "macos")]
fn metal(capture: Option<&std::path::Path>) {
    use inuit_gpu::{Renderer, Source};
    use inuit_window::Frames;
    use objc2::rc::autoreleasepool;
    use objc2_metal::MTLCommandBuffer;
    use std::time::Instant;

    const SCREEN: &str = include_str!("../../../examples/companion/CompanionScreen.inui");
    const FONT: &[u8] = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
    const W: u32 = 780;
    const H: u32 = 1688;
    let data = workload();
    let changed = edited_workload(&data);
    let start = Instant::now();
    let ir = inuit_crepus::lower_for_inuit(SCREEN).unwrap();
    println!("lower {}", start.elapsed().as_secs_f64() * 1e6);

    let first = (Instant::now(), cpu_ns());
    let mut host = inuit::Host::with_room(FONT.to_vec(), 0, 16 * 1024 * 1024).unwrap();
    let renderer = Renderer::new().unwrap();
    let texture = renderer.texture(W, H).unwrap();
    let mut submitted = 0;
    let mut baseline = None;
    let mut draw = |number: usize, (ready, clock): (Instant, u64), source: Source<'_>| {
        autoreleasepool(|_| {
            let encoding = Instant::now();
            let commands = renderer.commit(&source, &texture, W, H).unwrap();
            let commit = Instant::now();
            let cpu = cpu_ns() - clock;
            commands.waitUntilCompleted();
            let wait = commit.elapsed();
            assert!(commands.error().is_none(), "{:?}", commands.error());
            let gpu = commands.GPUEndTime() - commands.GPUStartTime();
            assert!(gpu.is_finite() && gpu > 0.0);
            assert_eq!(submitted, number);
            submitted += 1;
            let count = source.records.len();
            assert!(count > 0);
            assert_eq!(count, *baseline.get_or_insert(count) + usize::from(number > 140 && number % 2 == 1));
            println!("{number} {} {} {} {} 0 {} {W} {H} {count}",
                (commit - ready).as_secs_f64() * 1e6, cpu as f64 / 1e3, gpu * 1e6,
                wait.as_secs_f64() * 1e6, (commit - encoding).as_secs_f64() * 1e6);
            if let Some(dir) = capture.filter(|_| matches!(number, 140 | 279 | 280)) {
                let picture = renderer.render(&source, W, H).unwrap();
                let path = dir.join(format!("rows-{number}.png"));
                inuit::write_png(path.to_str().unwrap(), W, H, &picture.pixels).unwrap();
            }
        });
    };
    for number in 0..=140 {
        let ready = if number == 0 { first } else { (Instant::now(), cpu_ns()) };
        let frame = host.frame(ir.as_bytes(), data.as_bytes(), 390., 844., 2.).unwrap();
        draw(number, ready, Source { records: frame.records, masks: &frame.pages, pictures: &frame.images, marks: &frame.marks });
    }
    let mut screen = inuit::ScreenFrames::new(host, SCREEN, data.as_bytes()).unwrap();
    let handle = screen.handle();
    for number in 141..=280 {
        let bytes = if number % 2 == 1 { changed.as_bytes() } else { data.as_bytes() };
        let ready = (Instant::now(), cpu_ns());
        assert!(handle.set_data(bytes).unwrap());
        screen.frame(390., 844., 2., &[], &mut |source| draw(number, ready, source)).unwrap();
    }
    assert_eq!(submitted, 281);
}
