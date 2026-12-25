use inuit_anim::{Slot, Spring, Store};
use std::{hint::black_box, time::Instant};

const SPRINGS: usize = 1_000;
const CHUNK: usize = 250;

// Never pass Inuit's private Slot or Sample layout across the ABI.
#[repr(C)]
struct Segment {
    value: f64,
    velocity: f64,
    target: f64,
    stiffness: f64,
    half_damping: f64,
    root_gap: f64,
    seconds: f64,
    since: f64,
}

type Frame = [[u64; 2]; SPRINGS];

unsafe extern "C" {
    fn zig_springs(segments: *const Segment, times: *const f64, count: usize, out: *mut Frame);
    fn in_springs(
        segments: *const Segment,
        times: *const f64,
        count: usize,
        out: *mut Frame,
        sample: *mut [u64; 4],
    );
}

fn inputs(store: &mut Store<'_>) -> Vec<Segment> {
    let mut segments = Vec::with_capacity(SPRINGS);
    for i in 0..SPRINGS {
        // Integral root gaps give both implementations identical coefficients.
        let a = (5 + i % 11) as f64;
        let b = match i % 3 {
            0 => 0.,
            1 => (1 + i % 4) as f64,
            _ => (1 + i % 31) as f64,
        };
        let stiffness = if i % 3 == 1 {
            a * a - b * b
        } else {
            a * a + b * b
        };
        let spring = Spring::physical(stiffness, 2. * a).unwrap();
        let target = i as f64 - 499.5;
        let since = (1 + i % 17) as f64 / 1024.;
        // Retarget in flight so both position and velocity contribute.
        store.set_target(i, -target, spring, 0.).unwrap();
        let start = store.sample(i, since).unwrap();
        store.set_target(i, target, spring, since).unwrap();
        assert!(since + spring.settling_time() > 1.);
        segments.push(Segment {
            value: start.value,
            velocity: start.velocity,
            target,
            stiffness,
            half_damping: a,
            root_gap: b,
            seconds: spring.settling_time(),
            since,
        });
    }
    segments
}

fn rust(store: &Store<'_>, times: &[f64], out: &mut [Frame]) {
    for (&time, frame) in times.iter().zip(out) {
        for (i, pair) in frame.iter_mut().enumerate() {
            let sample = store.sample(i, time).unwrap();
            *pair = [sample.value.to_bits(), sample.velocity.to_bits()];
        }
    }
}

fn foreign(lang: usize, segments: &[Segment], times: &[f64], out: &mut [Frame]) {
    assert_eq!(segments.len(), SPRINGS);
    assert_eq!(times.len(), out.len());
    // SAFETY: both ports read SPRINGS segments and write one frame per time.
    // inuit-spring-value uses two extra words for the sine and cosine, so
    // it cannot write directly into a two-word position and velocity pair.
    unsafe {
        if lang == 1 {
            zig_springs(
                segments.as_ptr(),
                times.as_ptr(),
                times.len(),
                out.as_mut_ptr(),
            );
        } else {
            in_springs(
                segments.as_ptr(),
                times.as_ptr(),
                times.len(),
                out.as_mut_ptr(),
                &mut [0; 4],
            );
        }
    }
}

pub fn measure(n: usize, moments: usize) -> String {
    let mut slots = vec![Slot::default(); SPRINGS];
    let mut store = Store::new(&mut slots);
    let segments = inputs(&mut store);
    let times: Vec<_> = (1..=moments)
        .map(|i| 0.02 + 0.98 * (i as f64 / moments as f64))
        .collect();
    let mut out = vec![[[0; 2]; SPRINGS]; CHUNK];
    let mut expected = out.clone();
    let mut differences = [0; 3];
    for chunk in times.chunks(CHUNK) {
        rust(&store, chunk, &mut expected);
        for lang in 1..3 {
            out.fill([[u64::MAX; 2]; SPRINGS]);
            foreign(lang, &segments, chunk, &mut out);
            differences[lang] += out
                .iter()
                .flatten()
                .zip(expected.iter().flatten())
                .filter(|(a, b)| a != b)
                .count();
        }
    }
    println!(
        "spring pairs={} differences={differences:?}",
        SPRINGS * moments
    );
    assert_eq!(differences, [0; 3]);
    crate::rounds(
        n,
        &format!("1,000 springs × {moments} moments"),
        crate::ALL,
        |lang| {
            let start = Instant::now();
            for chunk in times.chunks(CHUNK) {
                if lang == 0 {
                    rust(black_box(&store), chunk, &mut out);
                } else {
                    foreign(lang, black_box(&segments), chunk, &mut out);
                }
                black_box(&out);
            }
            (start.elapsed().as_secs_f64() * 1000., differences[lang])
        },
    )
}
