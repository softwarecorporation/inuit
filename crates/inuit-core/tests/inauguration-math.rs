//! Compares the arithmetic of rectangles and of rounding as the Rust does it
//! and as Inauguration does it.
//!
//! `inaug/scene/math.in` holds `clamp`, `floor`, `ceil`, `round`, `sqrt` and the
//! arithmetic of a rectangle of `inuit_core::math` written in Inauguration with
//! numbers of 32 bits. That file needs a compiler that has the type `f32`. When such a
//! compiler has built its library for this machine, the library is linked here
//! and each function is called through C with the 32 bits of the same numbers
//! as the Rust function, over the cases of `common/rects.rs`: the numbers at
//! their edges two and three at a time, and millions of patterns of bits, with
//! the NaNs that operations make, since the Rust and the port run here on the
//! same kind of machine. For inflation with two NaNs, check the emitted
//! operand order separately because Rust can reorder the calculation.
//! Without the library the test prints one line and passes.

#[path = "common/rects.rs"]
mod rects;

use rects::Ask;

/// What the four words a rectangle is written to hold before the call.
const UNWRITTEN: usize = 0xa5a5_a5a5;

// Vectorizing Rect::inflated can multiply the offset by 1 before subtraction.
// That quiets a signalling NaN and can change which of two payloads survives.
#[inline(never)]
fn scalar_origin(origin: f32, offset: f32) -> u32 {
    (origin - offset).to_bits()
}

#[test]
fn logical_edges_round_before_scaling() {
    let Some(math) = inuit_inaug::math() else { return };
    for scale in [1_f32, 1.25, 1.5, 2., 3.] {
        for edge in [-21.5_f32, -0.5, 0., f32::from_bits(0.5_f32.to_bits() - 1), 0.5, 21.5, 256.18, 16_777_216.] {
            let device = edge * scale;
            // SAFETY: this entry point only takes and returns f32 bit patterns.
            let result = unsafe { (math.snap)(device.to_bits(), scale.to_bits()) };
            assert_eq!(f32::from_bits(result), (device / scale).round() * scale, "{edge} at {scale}x");
        }
    }
}

#[test]
fn rectangles_in_inauguration_match_rust() {
    let Some(inaug) = inuit_inaug::math() else {
        println!("inauguration: the library of inaug/scene/math.in is not linked into this test, so nothing was compared.");
        return;
    };

    let mut out = [UNWRITTEN; 4];
    let cases = rects::for_each(1, true, |case| {
        let context = format!("{:?}", case.ask);
        // SAFETY: every function writes only to the four words lent to it.
        let (given, written): (Vec<u32>, [usize; 4]) = unsafe {
            let plain = |bits: u32| vec![bits];
            match case.ask {
                Ask::Clamp([value, low, high]) => (plain((inaug.clamp)(value, low, high)), out),
                Ask::Floor(value) => (plain((inaug.floor)(value)), out),
                Ask::Ceil(value) => (plain((inaug.ceil)(value)), out),
                Ask::Round(value) => (plain((inaug.round)(value)), out),
                Ask::Sqrt(value) => (plain((inaug.sqrt)(value)), out),
                Ask::Right([x, w]) => (plain((inaug.right)(x, w)), out),
                Ask::Bottom([y, h]) => (plain((inaug.bottom)(y, h)), out),
                Ask::Empty([w, h]) => (vec![(inaug.is_empty)(w, h) as u32], out),
                Ask::Contains([x, y, w, h, px, py]) => (vec![(inaug.contains)(x, y, w, h, px, py) as u32], out),
                Ask::Meet(values) => {
                    out.fill(UNWRITTEN);
                    let met = (inaug.intersect)(values[0], values[1], values[2], values[3], values[4], values[5], values[6], values[7],
                        out.as_mut_ptr(),
                    );
                    let written = out;
                    let bits: Vec<u32> = written.iter().map(|word| *word as u32).collect();
                    (if met == 1 { vec![1, bits[0], bits[1], bits[2], bits[3]] } else { vec![0] }, written)
                }
                Ask::Inflate(values) => {
                    out.fill(UNWRITTEN);
                    let returned = (inaug.inflated)(values[0], values[1], values[2], values[3], values[4], values[5],
                        out.as_mut_ptr(),
                    );
                    let written = out;
                    (vec![returned as u32, written[0] as u32, written[1] as u32, written[2] as u32, written[3] as u32], written)
                }
                Ask::Device(values) => {
                    let [x, y, w, h, px, py, left, top] = values.map(f32::from_bits);
                    let rect = inuit_inaug::device_rect([x, y, w, h], [px, py], [left, top]).unwrap();
                    (rect.map(f32::to_bits).to_vec(), out)
                }
            }
        };
        if let Ask::Inflate([x, y, w, h, dx, dy]) = case.ask {
            assert_eq!(given[0], 0, "the code: {context}");
            let mut expected: [u32; 4] = case.expected[..].try_into().unwrap();
            for (slot, value, offset) in [(0, x, dx), (1, y, dy), (2, w, dx), (3, h, dy)] {
                let (a, b) = (f32::from_bits(value), f32::from_bits(offset));
                if a.is_nan() && b.is_nan() {
                    assert!(f32::from_bits(expected[slot]).is_nan(), "{context}");
                    expected[slot] = if slot < 2 {
                        scalar_origin(a, b)
                    } else {
                        // Rust can swap even a scalar add. Both emitters add the
                        // size first, after doubling has quieted the offset.
                        value | 0x0040_0000
                    };
                }
            }
            assert_eq!(&given[1..], &expected, "{context}");
        } else {
            assert_eq!(given, case.expected, "{context}");
        }
        if let Ask::Meet(values) = case.ask {
            if case.expected[0] == 0 {
                // Nothing is written when the rectangles do not meet.
                assert_eq!(written, [UNWRITTEN; 4], "the words lent: {values:?}");
            } else {
                let bits: Vec<u32> = written.iter().map(|word| *word as u32).collect();
                assert_eq!(&bits[..], &case.expected[1..], "the words lent: {values:?}");
            }
        }
    });
    println!("{cases} calls passed, checking dual-NaN inflation against scalar origins and quieted size bits.");
}
