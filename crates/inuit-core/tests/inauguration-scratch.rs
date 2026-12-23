//! Compare the two arenas over the same addresses. Neither writes the block,
//! and no slice returned by Rust survives the operation that requested it.

use inuit_core::scratch::{Mark, Scratch};
use inuit_inaug::{Arena, Way};

const ALIGNMENTS: [usize; 8] = [0, 1, 2, 3, 4, 8, 16, 32];

struct Pair<'a> {
    rust: Scratch<'a>,
    inaug: &'static Arena,
    words: [usize; 3],
    base: usize,
    cases: usize,
}

impl<'a> Pair<'a> {
    fn new(inaug: &'static Arena, block: &'a mut [u8]) -> Self {
        let base = block.as_mut_ptr();
        let mut words = [0; 3];
        // SAFETY: the words are separate from the block, which lives as long as the pair.
        assert_eq!(unsafe { (inaug.start)(words.as_mut_ptr(), base, block.len()) }, 0);
        let mut pair = Self { rust: Scratch::new(block), inaug, words, base: base as usize, cases: 0 };
        pair.check();
        pair
    }

    fn check(&mut self) {
        // SAFETY: start initialized all three words.
        let used = unsafe { (self.inaug.used)(self.words.as_ptr()) };
        let remaining = unsafe { (self.inaug.remaining)(self.words.as_ptr()) };
        assert_eq!((used, remaining), (self.rust.used(), self.rust.remaining()), "step {}", self.cases);
        self.cases += 1;
    }

    fn alloc(&mut self, len: usize, align: usize) {
        let used = self.rust.used();
        let expected = self.rust.alloc(len, align)
            .map(|bytes| bytes.as_ptr() as usize - self.base)
            .map_err(|full| full.needed);

        let mut needed = 0;
        // SAFETY: only the arena words and the separate size can be written.
        let address = unsafe { (self.inaug.alloc)(self.words.as_mut_ptr(), len, align, &mut needed) };
        let actual = if address.is_null() {
            Err(needed)
        } else {
            assert_eq!(needed, 0);
            Ok(address as usize - self.base)
        };
        assert_eq!(actual, expected, "alloc({len}, {align}) after {used} bytes");
        self.check();
    }

    fn mark(&mut self) -> (Mark, usize) {
        // SAFETY: the arena is initialized and live.
        let offset = unsafe { (self.inaug.mark)(self.words.as_ptr()) };
        assert_eq!(offset, self.rust.used());
        self.check();
        (self.rust.mark(), offset)
    }

    fn reset(&mut self, (mark, offset): (Mark, usize)) {
        // SAFETY: no allocation is used after the call.
        unsafe { self.rust.reset_to(mark) };
        assert_eq!(unsafe { (self.inaug.reset_to)(self.words.as_mut_ptr(), offset) }, 0);
        self.check();
    }
}

#[test]
fn scratch_in_inauguration_matches_rust() {
    let Some(inaug) = inuit_inaug::arena() else {
        println!("inauguration: the library of inaug/data/scratch.in is not linked into this test, so nothing was compared. The build of inuit-inaug links it when it finds Inauguration's compiler `in` on the PATH or in ~/.cargo/bin and INUIT_INAUGURATION is not off.");
        return;
    };
    // Keep the direct function table, but route Scratch through its Rust implementation.
    inuit_inaug::choose(Way::Rust);
    assert!(inuit_inaug::arena().is_none());
    let mut block = [0u8; 64];
    let mut cases = 0;
    for size in 0..=64 {
        for prefix in 0..=7 {
            for len in (0..=6).chain([usize::MAX - 1, usize::MAX]) {
                for align in ALIGNMENTS {
                    let mut pair = Pair::new(inaug, &mut block[..size]);
                    pair.alloc(prefix, 1);
                    pair.alloc(len, align);
                    cases += pair.cases;
                }
            }
        }
    }

    // Crossing the sign bit is valid. Only a carry out of the word saturates.
    let high = 1usize << (usize::BITS - 1);
    for align in [1, 16, high] {
        let mut pair = Pair::new(inaug, &mut block);
        pair.alloc(3, 1);
        for len in [high - 4, high - 3, high, usize::MAX - 4, usize::MAX - 3, usize::MAX - 2] {
            pair.alloc(len, align);
        }
        cases += pair.cases;
    }

    // Mark is opaque. Get offsets never marked in the tested arena from a
    // second Scratch, including one beyond the entire block.
    let mut other = [0; 65];
    let mut source = Scratch::new(&mut other);
    source.alloc(7, 1).unwrap();
    let untaken = (source.mark(), source.used());
    source.alloc(58, 1).unwrap();
    let beyond = (source.mark(), source.used());
    for order in [[0, 1, 2], [0, 2, 1], [1, 0, 2], [1, 2, 0], [2, 0, 1], [2, 1, 0]] {
        let mut pair = Pair::new(inaug, &mut block);
        let marks = [3, 8, 5].map(|len| {
            pair.alloc(len, 1);
            pair.mark()
        });
        pair.reset(beyond);
        for index in order {
            pair.reset(marks[index]);
        }
        pair.alloc(10, 1);
        pair.reset(untaken);
        pair.alloc(1, 8);
        cases += pair.cases;
    }

    let mut pair = Pair::new(inaug, &mut block);
    let mut marks = [pair.mark(); 8];
    let mut seed = 0x517c_c1b7_2722_0a95u64;
    for _ in 0..100_000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let slot = (seed >> 8) as usize % marks.len();
        match seed % 4 {
            // Keep the initial mark so a full arena cannot stay full forever.
            0 if slot != 0 => marks[slot] = pair.mark(),
            1 => pair.reset(marks[slot]),
            _ => pair.alloc((seed >> 16) as usize % 17, ALIGNMENTS[(seed >> 24) as usize % 8]),
        }
    }
    cases += pair.cases;
    inuit_inaug::choose(Way::Built);
    println!("{cases} cases of the scratch arena compared.");
}
