//! Shared host/guest cases for capped growth. The oracle mirrors the private
//! `grow_children` in `src/lib.rs`, exposing the unused room for the ABI.

#[derive(Clone, Debug)]
pub struct Case {
    /// Triples of main size, maximum and grow factor.
    pub children: Vec<[f32; 3]>,
    pub left: f32,
}

pub fn answer(case: &Case) -> (Vec<[f32; 3]>, f32) {
    let mut plan = case.children.clone();
    let mut left = case.left;
    while left > 0.0 {
        let total: f64 = plan.iter().map(|child| f64::from(child[2])).sum();
        if total == 0.0 {
            return (plan, left);
        }
        let fraction = f64::from(left) / total;
        let mut frozen = false;
        for [main, max, grow] in &mut plan {
            if *grow > 0.0 && fraction * f64::from(*grow) >= f64::from(*max - *main) {
                left -= *max - *main;
                *main = *max;
                *grow = 0.0;
                frozen = true;
            }
        }
        if !frozen {
            for [main, _, grow] in &mut plan {
                *main += (fraction * f64::from(*grow)) as f32;
            }
            return (plan, 0.0);
        }
    }
    (plan, left)
}

/// All cases are deterministic and small enough to run unchanged on the guest.
pub fn for_each(mut visit: impl FnMut(Case)) -> usize {
    let mut count = 0;
    let mut give = |children, left| {
        visit(Case { children, left });
        count += 1;
    };
    // Separate freeze rounds, exact exhaustion, then room left with all frozen.
    for left in [32.0, 105.0, 110.0] {
        give(vec![[100.0, 105.0, 1.0], [12.0, 12.0, 0.0], [60.0, 80.0, 2.0], [80.0, 160.0, 0.5]], left);
    }
    // Subtracting the capped factor from the rounded total would lose both
    // siblings. They must still split the remaining 12 points as 3 and 9.
    give(vec![[0., 20., 1.], [0., 4., f32::MAX], [0., 20., 3.]], 16.);
    // Every child freezes, but f32 subtraction leaves a negative remainder.
    give(vec![[0.0, 0.1, 0.1], [0.0, 0.3, 0.3], [0.0, 0.2, 0.2]], 0.6);
    let factors = [0.0, f32::from_bits(1), f32::MIN_POSITIVE, 1.0, f32::MAX];
    for n in 0..=3 {
        for main in [0.0, 10.0] {
            for max in [10.0, 100.0, f32::INFINITY] {
                for factor in factors {
                    for left in [-1.0, -0.0, 0.0, 10.0, f32::MAX] {
                        give(vec![[main, max, factor]; n], left);
                    }
                }
            }
        }
    }
    let mut seed = 0x517c_c1b7_2722_0a95u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    for _ in 0..2048 {
        let n = 1 + (next() % 12) as usize;
        let children = (0..n).map(|_| {
            let main = (next() % 4096) as f32 / 8.0;
            let max = main + (next() % 2048) as f32 / 8.0;
            let factor = if next() % 2 == 0 {
                factors[(next() % factors.len() as u64) as usize]
            } else {
                f32::from_bits((next() as u32) % 0x7f80_0000)
            };
            [main, max, factor]
        }).collect();
        give(children, (next() % 16384) as f32 / 8.0);
    }
    count
}
