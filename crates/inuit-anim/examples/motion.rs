//! Shortest time per sweep of moving slots over 30 batches.
//!
//! ```text
//! cargo run --release -p inuit-anim --example motion
//! ```

use std::hint::black_box;
use std::time::{Duration, Instant};

use inuit_anim::{Slot, Spring, Store};

fn main() {
    let spring = Spring::duration(1.0, 0.5).unwrap();
    for (stage, count) in [("sample", 1), ("sample", 100), ("sample", 1000), ("retarget", 1000)] {
        let sweeps = 10_000 / count;
        let mut shortest = Duration::MAX;
        for _ in 0..30 {
            let mut slots = [Slot::default(); 1000];
            let mut store = Store::new(&mut slots);
            for index in 0..count {
                store.set_target(index, 1.0, spring, 0.0).unwrap();
            }

            let started = Instant::now();
            if stage == "sample" {
                for _ in 0..sweeps {
                    let time = black_box(0.125);
                    for index in 0..count {
                        black_box(store.sample(index, time).unwrap());
                    }
                }
            } else {
                // Reverse the target every eighth of a second, before the spring settles.
                for step in 1..=sweeps {
                    let time = step as f64 * 0.125;
                    let target = if step % 2 == 1 { -1.0 } else { 1.0 };
                    for index in 0..count {
                        store.set_target(index, target, spring, time).unwrap();
                    }
                    black_box(&store);
                }
            }
            shortest = shortest.min(started.elapsed());
        }
        let min_us = shortest.as_secs_f64() * 1e6 / sweeps as f64;
        println!(r#"{{"stage":"{stage}","slots":{count},"min_us":{min_us:.4}}}"#);
    }
}
