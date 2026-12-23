//! The cases on which the shrinking of the children of a stack in Inauguration
//! is compared with the Rust, and what the Rust gives for each of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-shrink.rs` in this crate, which calls the library on this Mac,
//! and `inauguration-shrink-guest.rs` in `inuit-abi`, which runs the code the
//! compiler writes for the guest. The Rust is the measure: `shrink_children`
//! of `src/lib.rs` is written out here as it is there, since it is private.
//!
//! A case is a list of children, each with the size a stack has decided for it
//! along the main axis, its minimum and its factor, as `shrink_children` is
//! lent them, and the shortage to divide among them. The sizes, the minima and
//! the factors come from a small set and from patterns of bits from a fixed
//! seed. The Rust does not say which NaN an operation makes, so a NaN in a
//! result is compared as a NaN.

/// One child as a stack has decided for it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Child {
    /// The size along the main axis.
    pub main: f32,
    /// The smallest size it may take.
    pub least: f32,
    /// The share of the shortage it takes.
    pub factor: f32,
}

/// One call.
#[derive(Clone, Debug)]
pub struct Case {
    pub children: Vec<Child>,
    /// The shortage, positive when the stack has too little room.
    pub deficit: f32,
}

/// Freezes children at their minima and divides the remaining shortage again,
/// as `shrink_children` does in the Rust. Gives the children afterwards and
/// the shortage that is left.
pub fn answer(case: &Case) -> (Vec<Child>, f32) {
    // Freeze children at their minima and divide the remaining shortage again.
    // Until a child freezes, its main size is still its original basis. Multiply
    // in f64 so even a large finite factor times a size stays finite.
    fn shrink_children(plan: &mut [Child], mut deficit: f32) -> f32 {
        let weight = |child: &Child, factor: f32| f64::from(child.main) * f64::from(factor);
        loop {
            let total: f64 = plan.iter().map(|child| weight(child, child.factor)).sum();
            if total == 0.0 {
                return deficit;
            }
            let fraction = f64::from(deficit) / total;
            let mut frozen = false;
            for child in plan.iter_mut() {
                if child.factor > 0.0 && fraction * weight(child, child.factor) >= f64::from(child.main - child.least) {
                    deficit -= child.main - child.least;
                    child.main = child.least;
                    child.factor = 0.0;
                    frozen = true;
                }
            }
            if !frozen {
                for child in plan.iter_mut() {
                    child.main -= (fraction * weight(child, child.factor)) as f32;
                }
                return 0.0;
            }
        }
    }
    let mut plan = case.children.clone();
    let left = shrink_children(&mut plan, case.deficit);
    (plan, left)
}

/// True when two numbers are the same, a NaN being the same as any NaN.
#[allow(dead_code)]
pub fn same(first: f32, second: f32) -> bool {
    first.to_bits() == second.to_bits() || (first.is_nan() && second.is_nan())
}

/// True when the children a call gives are the ones the Rust gives.
#[allow(dead_code)]
pub fn same_children(given: &[Child], expected: &[Child]) -> bool {
    given.len() == expected.len()
        && given.iter().zip(expected).all(|(g, e)| same(g.main, e.main) && same(g.least, e.least) && same(g.factor, e.factor))
}

/// The numbers the cases are made of.
const NUMBERS: [u32; 20] = [
    0x0000_0000,
    0x8000_0000,
    0x3f80_0000,
    0xbf80_0000,
    0x4040_0000,
    0x4248_0000,
    0x3f00_0000,
    0x4120_0000,
    0x42c8_0000,
    0x0000_0001,
    0x7f80_0000,
    0xff80_0000,
    0x7fc0_0000,
    0x4b7f_ffff,
    0x0040_0000,
    0x3eaa_aaab,
    0xc0a0_0000,
    0x7f7f_ffff,
    0x4f00_0000,
    0x3f00_0001,
];

/// A xorshift64 generator. Every run starts from the same seed.
struct Gen(u64);

impl Gen {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn number(&mut self) -> f32 {
        f32::from_bits(if self.below(4) == 0 { self.next() as u32 } else { NUMBERS[self.below(20) as usize] })
    }
}

/// Gives the cases to `visit` and says how many it gave. When `every` is above
/// 1, it gives one case in `every` of those drawn from the seed, and every
/// other case.
pub fn for_each(every: usize, mut visit: impl FnMut(Case)) -> usize {
    assert!(every > 0, "a test reads at least one case in one");
    let mut given = 0;
    // With 40 missing, the first child freezes before the third. At 105 all
    // the room is gone; at 110 the fixed child still cannot give up the last 5.
    for deficit in [40.0, 105.0, 110.0] {
        visit(Case {
            children: vec![
                Child { main: 100.0, least: 95.0, factor: 1.0 },
                Child { main: 12.0, least: 0.0, factor: 0.0 },
                Child { main: 60.0, least: 40.0, factor: 2.0 },
                Child { main: 80.0, least: 0.0, factor: 0.5 },
            ],
            deficit,
        });
        given += 1;
    }
    // In f32 the room equals the deficit. Widening before subtraction
    // would leave the child above its minimum with a nonzero factor.
    visit(Case {
        children: vec![Child { main: 1.0, least: 0.1, factor: 1.0 }],
        deficit: 0.9,
    });
    given += 1;
    // Subtracting the middle child's weight from the rounded total loses
    // both siblings. They must still give up 3 and 9 points respectively.
    visit(Case {
        children: vec![
            Child { main: 10., least: 0., factor: 1. },
            Child { main: 10., least: 6., factor: f32::MAX },
            Child { main: 30., least: 0., factor: 1. },
        ],
        deficit: 16.,
    });
    given += 1;
    // Lists of up to three identical children, with four shortages.
    let sizes = [0.0f32, 10.0, 100.0, 0.5];
    let minima = [0.0f32, 5.0, 200.0];
    let factors = [0.0f32, 1.0, 0.5];
    for count in 0..=3 {
        for main in sizes {
            for least in minima {
                for factor in factors {
                    for deficit in [-1.0f32, -50.0, 0.0, 30.0] {
                        visit(Case { children: vec![Child { main, least, factor }; count], deficit });
                        given += 1;
                    }
                }
            }
        }
    }
    let mut random = Gen(0x517c_c1b7_2722_0a95);
    for seen in 0..240_000u64 {
        if seen % every as u64 != 0 {
            continue;
        }
        let count = 1 + random.below(12) as usize;
        let children = (0..count)
            .map(|_| Child { main: random.number(), least: random.number(), factor: random.number() })
            .collect();
        let deficit = if random.below(4) == 0 { f32::from_bits(random.next() as u32) } else { -(random.number().abs()) };
        visit(Case { children, deficit });
        given += 1;
    }
    given
}
