//! Times the text stage of Rover's companion screen: the layout, which
//! measures every text, and the making of the glyph masks.
//!
//! ```sh
//! cargo run --release -p inuit --example text_timing -- [font]
//! ```
//!
//! With no font named, the system font is used. Each stage runs 20 times to
//! warm up and 200 times more, and the median of those 200 is printed. The
//! companion screen is the one under `examples/companion`, with the context
//! `inuit-companion` makes from `rover-screen.jsonl`.
//!
//! The layout is measured with one face at weight 400 for every text. The host
//! looks a face up for each weight before it measures, which adds a search in
//! a short list to each text and nothing more. The masks are measured from an
//! empty atlas, so every glyph of the screen is drawn once.

use std::time::Instant;

use inuit_core::scratch::Scratch;
use inuit_core::read_view_ir;
use inuit_layout::layout;
use inuit_scene::{build, DrawRecord, ImageSource};
use inuit_text::{Atlas, Face, SingleFace};

/// The screen, and the context that binds it.
const SCREEN: &str = include_str!("../../../examples/companion/CompanionScreen.inui");
const CONTEXT: &str = r#"{"title":"Rover","subtitle":"Choose what Rover should do next.","linkStatus":"Local stub. No Rover is connected.","itemsTitle":"Actions","items":[{"id":0,"label":"Next track","tag":"run_tool"},{"id":1,"label":"Remind me","tag":"run_tool"},{"id":2,"label":"Open the Rover repository","tag":"open_url"},{"id":3,"label":"Copy the pairing code","tag":"copy"},{"id":4,"label":"What can the dongle do?","tag":"follow_up"}],"log":[{"caption":"Nothing sent yet","json":"Tap an item. The JSON sent to Rover appears here."}]}"#;

/// The size of the iPhone screen the companion is drawn for, in points, and
/// its scale.
const WIDTH: f32 = 390.0;
const HEIGHT: f32 = 844.0;
const SCALE: f32 = 2.0;

/// How often each stage runs before it is timed, and how often it is timed.
const WARM_UP: usize = 20;
const RUNS: usize = 200;

/// The screen has no picture, so nothing answers a picture's name.
struct NoPictures;

impl ImageSource for NoPictures {
    fn image(&mut self, _name: &str) -> Option<(u32, u32, u32)> {
        None
    }
}

/// The middle of a sorted list of durations, in microseconds.
fn median(times: &mut [std::time::Duration]) -> f64 {
    times.sort_unstable();
    times[times.len() / 2].as_secs_f64() * 1e6
}

fn main() {
    let named = std::env::args().nth(1);
    let (font, index) = match &named {
        Some(path) => (std::fs::read(path).unwrap_or_else(|error| panic!("{path}: {error}")), 0),
        None => inuit::system_font().unwrap(),
    };
    let face = Face::new(&font, index, 400).expect("the font is read");
    let ir = inuit_crepus::lower_for_inuit(SCREEN).expect("the screen lowers");
    let arena: &'static mut [u8] = Box::leak(vec![0u8; 4 * 1024 * 1024].into_boxed_slice());
    let mut layout_times = Vec::with_capacity(RUNS);
    let mut mask_times = Vec::with_capacity(RUNS);
    for run in 0..(WARM_UP + RUNS) {
        // The layout, with every text measured.
        let mut scratch = Scratch::new(&mut *arena);
        let screen = read_view_ir(ir.as_bytes(), Some(CONTEXT.as_bytes()), SCALE, &mut scratch).expect("the screen is read");
        let start = Instant::now();
        let _laid = layout(&screen, WIDTH * SCALE, HEIGHT * SCALE, &mut SingleFace(&face), &mut scratch).expect("the screen is laid out");
        let elapsed = start.elapsed();
        if run >= WARM_UP {
            layout_times.push(elapsed);
        }

        // The glyph masks, made into an empty atlas.
        let mut scratch = Scratch::new(&mut *arena);
        let screen = read_view_ir(ir.as_bytes(), Some(CONTEXT.as_bytes()), SCALE, &mut scratch).expect("the screen is read");
        let laid = layout(&screen, WIDTH * SCALE, HEIGHT * SCALE, &mut SingleFace(&face), &mut scratch).expect("the screen is laid out");
        let mut atlas = Atlas::new(&font, index, 1024);
        let mut records = vec![DrawRecord::fill([0.0; 4], [0.0; 4], 0); inuit::MAX_RECORDS];
        let start = Instant::now();
        let count = build(&screen, &laid, &mut atlas, &mut NoPictures, &mut scratch, &mut records).expect("the records are written");
        let elapsed = start.elapsed();
        if run >= WARM_UP {
            mask_times.push(elapsed);
        }
        if run == 0 {
            let glyphs: usize = laid.nodes.iter().filter_map(|node| node.text.as_ref()).map(|text| text.glyphs.len()).sum();
            println!(
                "{} nodes, {} texts with {} glyphs, {} drawing records, {} mask pages, font {:?}",
                screen.nodes.len(),
                laid.nodes.iter().filter(|node| node.text.is_some()).count(),
                glyphs,
                count,
                atlas.pages().len(),
                named.as_deref().unwrap_or("the system font")
            );
        }
    }
    println!("layout with text measurement: median {:.0} us over {RUNS} runs", median(&mut layout_times));
    println!("glyph masks into an empty atlas: median {:.0} us over {RUNS} runs", median(&mut mask_times));
}
