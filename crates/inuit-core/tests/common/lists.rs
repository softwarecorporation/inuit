//! The cases on which the list that grows in an arena in Inauguration is
//! compared with the Rust, and what the Rust gives for each step of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-list.rs` in this crate, which calls the library on this Mac, and
//! `inauguration-list-guest.rs` in `inuit-abi`, which runs the code the compiler
//! writes for the guest.
//!
//! A case is one step: opening a list, or pushing one item into an open list.
//! The steps of one list come one after another, and a list that fails is not
//! carried on, so a test replays the steps in the order they come.
//!
//! The items are of twelve kinds, from one byte to thirty-two and from no
//! alignment to thirty-two bytes, including an item of no bytes. Every list is
//! opened with no room, with one byte too little for each block it takes, with
//! exactly enough for every block and with room to spare, in arenas where no
//! byte, one byte and an odd number of bytes were handed out before the list
//! was opened. The largest capacities a word can hold are tried too.

use inuit_core::scratch::{Scratch, ScratchVec};
use std::mem::{align_of, size_of};
use std::slice;

/// What every arena starts with. A byte that still holds it was not written.
pub const FILL: u8 = 0xa5;

/// What a word lent to the opening of a list holds when the list was not
/// opened.
pub const UNWRITTEN: u64 = u64::MAX;

/// No case lends more bytes than this in all.
pub const MOST_ROOM: usize = PLENTY;

/// The block an arena is cut from: as large as the largest arena and aligned to
/// 64 bytes, so that an arena starts on every alignment an item has, on every
/// machine and on both sides. An allocator promises no such alignment, and the
/// room a list needs depends on it. Every byte of the block starts as `FILL`.
#[repr(align(64))]
pub struct Block([u64; PLENTY / 8]);

impl Block {
    /// A new block.
    pub fn filled() -> Self {
        Self([u64::from(FILL) * 0x0101_0101_0101_0101; PLENTY / 8])
    }

    /// Where the block is.
    pub fn address(&self) -> usize {
        self.0.as_ptr() as usize
    }

    /// The bytes of the block.
    pub fn bytes(&mut self) -> &mut [u8] {
        // SAFETY: a word is bytes and every byte count is allowed here.
        unsafe { slice::from_raw_parts_mut(self.0.as_mut_ptr().cast(), PLENTY) }
    }
}

/// An arena this large holds every list of these cases, over the bytes handed
/// out before the list was opened.
const PLENTY: usize = 4096;

/// One kind of item: its name, its size and its alignment.
#[derive(Clone, Copy)]
pub struct Kind {
    pub name: &'static str,
    pub size: usize,
    pub align: usize,
    /// Reads a plan with the Rust list of items of this kind, and gives each
    /// step to the visitor.
    run: fn(&Plan, &mut dyn FnMut(&Case)),
}

/// What one list is asked to do: the kind of its items, the room it is opened
/// with, how many items are pushed, the bytes handed out before it is opened
/// and the size of the arena.
#[derive(Clone, Copy)]
pub struct Plan {
    pub kind: Kind,
    pub capacity: usize,
    pub pushes: usize,
    pub before: usize,
    pub room: usize,
}

/// One step of a list.
pub enum Step {
    /// The list is opened with room for `count` items.
    Open { count: usize },
    /// An item whose bytes are given is pushed into the open list.
    Push { value: Vec<u8> },
}

/// One step, and what the Rust gives for it.
pub struct Case {
    /// The plan the step belongs to.
    pub plan: Plan,
    /// The step.
    pub step: Step,
    /// 0 when the step was done, and 3 when the arena had not the room.
    pub status: u64,
    /// The size the arena needed, when it had not the room.
    pub needed: u64,
    /// What the five words of the list must hold afterwards: the address of the
    /// block as bytes after the first byte of the arena, the room for items,
    /// the number of items, the size of one item and its alignment. After a
    /// list was not opened, they are `UNWRITTEN`.
    pub words: [u64; 5],
    /// The bytes handed out when the Rust has returned.
    pub used: usize,
    /// The bytes of the arena when the Rust has returned.
    pub arena: Vec<u8>,
}

impl Case {
    /// The step in one line, for a message.
    pub fn describe(&self) -> String {
        let step = match &self.step {
            Step::Open { count } => format!("opening a list of {} items of {}", count, self.plan.kind.name),
            Step::Push { .. } => format!("pushing an item of {}", self.plan.kind.name),
        };
        format!("{step} in an arena of {} bytes after {}", self.plan.room, self.plan.before)
    }
}

/// An item of a list, for the Rust list.
trait Item: Copy {
    const NAME: &'static str;
    /// The item at a position.
    fn make(index: usize) -> Self;
}

/// The bytes of an item.
fn bytes<T: Sized>(item: &T) -> Vec<u8> {
    // SAFETY: an item is its bytes, whatever they are, and nothing is written through them.
    unsafe { slice::from_raw_parts((item as *const T).cast::<u8>(), size_of::<T>()) }.to_vec()
}

impl Item for u8 {
    const NAME: &'static str = "one byte";
    fn make(index: usize) -> Self {
        index as u8
    }
}

impl Item for u16 {
    const NAME: &'static str = "two bytes";
    fn make(index: usize) -> Self {
        (index as u16).wrapping_mul(0x9ab3)
    }
}

impl Item for u32 {
    const NAME: &'static str = "four bytes";
    fn make(index: usize) -> Self {
        (index as u32).wrapping_mul(0x9ab3_c1d7)
    }
}

impl Item for u64 {
    const NAME: &'static str = "eight bytes";
    fn make(index: usize) -> Self {
        (index as u64).wrapping_mul(0x9ab3_c1d7_5e1f_0325)
    }
}

impl Item for u128 {
    const NAME: &'static str = "sixteen bytes";
    fn make(index: usize) -> Self {
        (index as u128).wrapping_mul(0x9ab3_c1d7_5e1f_0325_7410_a698_d4c2_efe1)
    }
}

impl Item for bool {
    const NAME: &'static str = "a flag";
    fn make(index: usize) -> Self {
        index % 3 == 0
    }
}

impl Item for char {
    const NAME: &'static str = "a character";
    fn make(index: usize) -> Self {
        char::from_u32(0x41 + index as u32 % 0x500).unwrap()
    }
}

impl Item for (u8, u8, u8) {
    const NAME: &'static str = "three loose bytes";
    fn make(index: usize) -> Self {
        (index as u8, 3, 0xfe)
    }
}

impl Item for [u16; 5] {
    const NAME: &'static str = "five short words";
    fn make(index: usize) -> Self {
        [index as u16, 1, 2, 3, 0x9ab3]
    }
}

impl Item for [u64; 3] {
    const NAME: &'static str = "three words";
    fn make(index: usize) -> Self {
        [index as u64, 1, 2]
    }
}

/// An item with an alignment of 32 bytes and no byte left to chance. An item
/// with padding would not do: the Rust copies only the fields of an item and
/// leaves its padding as it was.
#[derive(Clone, Copy)]
#[repr(align(32))]
struct Wide(
    // Only the bytes of the item are read, through the whole item.
    #[allow(dead_code)]
    [u8; 32],
);

impl Item for Wide {
    const NAME: &'static str = "an item aligned to 32 bytes";
    fn make(index: usize) -> Self {
        let mut bytes = [index as u8; 32];
        bytes[31] = 0xa5;
        Self(bytes)
    }
}

impl Item for () {
    const NAME: &'static str = "no bytes";
    fn make(_: usize) -> Self {}
}

/// A kind of item for the Rust type `T`.
fn kind<T: Item>() -> Kind {
    Kind {
        name: T::NAME,
        size: size_of::<T>(),
        align: align_of::<T>(),
        run: run_of::<T>,
    }
}

/// The twelve kinds of item.
pub fn kinds() -> Vec<Kind> {
    vec![
        kind::<u8>(),
        kind::<u16>(),
        kind::<u32>(),
        kind::<u64>(),
        kind::<u128>(),
        kind::<bool>(),
        kind::<char>(),
        kind::<(u8, u8, u8)>(),
        kind::<[u16; 5]>(),
        kind::<[u64; 3]>(),
        kind::<Wide>(),
        kind::<()>(),
    ]
}

/// Reads a plan with the Rust list of items of the kind `T`.
fn run_of<T: Item>(plan: &Plan, visit: &mut dyn FnMut(&Case)) {
    let mut block = Block::filled();
    let base = block.address();
    let buffer = &mut block.bytes()[..plan.room];
    let arena = || {
        // SAFETY: the bytes are read between two steps, when nothing writes them.
        unsafe { slice::from_raw_parts(base as *const u8, plan.room) }.to_vec()
    };
    let words_of = |list: &ScratchVec<'_, T>, room: usize| -> [u64; 5] {
        // An item of no bytes has no block to place.
        let block = if size_of::<T>() == 0 { 0 } else { list.as_slice().as_ptr() as usize - base };
        [block as u64, room as u64, list.len() as u64, size_of::<T>() as u64, align_of::<T>() as u64]
    };

    let mut scratch = Scratch::new(buffer);
    if plan.before > 0 {
        // The bytes handed out first are one block.
        scratch
            .alloc(plan.before, 1)
            .unwrap_or_else(|full| panic!("the block before the list fits: {full:?} for {} items of {}, {} pushed, {} bytes before, room {}", plan.capacity, plan.kind.name, plan.pushes, plan.before, plan.room));
    }
    // The Rust list keeps its room to itself. It is the room the list was
    // opened with, and twice the number of items each time the list was full.
    let mut room = plan.capacity;
    let mut list = match ScratchVec::<T>::with_capacity(&mut scratch, plan.capacity) {
        Err(full) => {
            let full = full.needed;
            visit(&Case {
                plan: *plan,
                step: Step::Open { count: plan.capacity },
                status: 3,
                needed: full as u64,
                words: [UNWRITTEN; 5],
                used: scratch.used(),
                arena: arena(),
            });
            return;
        }
        Ok(list) => list,
    };
    visit(&Case {
        plan: *plan,
        step: Step::Open { count: plan.capacity },
        status: 0,
        needed: 0,
        words: words_of(&list, room),
        used: scratch.used(),
        arena: arena(),
    });
    for index in 0..plan.pushes {
        let value = T::make(index);
        let was = list.len();
        if let Err(full) = list.push(&mut scratch, value) {
            visit(&Case {
                plan: *plan,
                step: Step::Push { value: bytes(&value) },
                status: 3,
                needed: full.needed as u64,
                words: words_of(&list, room),
                used: scratch.used(),
                arena: arena(),
            });
            return;
        }
        if was == room {
            room = was.saturating_mul(2).max(1);
        }
        visit(&Case {
            plan: *plan,
            step: Step::Push { value: bytes(&value) },
            status: 0,
            needed: 0,
            words: words_of(&list, room),
            used: scratch.used(),
            arena: arena(),
        });
    }
}

/// Calls `visit` with every case and says how many there were.
pub fn for_each(mut visit: impl FnMut(&Case)) -> usize {
    // ScratchVec also uses the linked allocator unless the oracle opts out.
    inuit_inaug::choose(inuit_inaug::Way::Rust);
    assert!(inuit_inaug::arena().is_none());
    let mut cases = 0;
    let mut play = |plan: &Plan| {
        (plan.kind.run)(plan, &mut |case| {
            visit(case);
            cases += 1;
        });
    };
    // The bytes one plan needs when the arena holds them all.
    let needed = |plan: &Plan| -> usize {
        let mut used = 0;
        (plan.kind.run)(&Plan { room: PLENTY, ..*plan }, &mut |case| used = case.used);
        used
    };
    // The bytes handed out after each step of a plan that holds them all.
    let along = |plan: &Plan| -> Vec<usize> {
        let mut seen = vec![];
        (plan.kind.run)(&Plan { room: PLENTY, ..*plan }, &mut |case| seen.push(case.used));
        seen.sort_unstable();
        seen.dedup();
        seen
    };

    for kind in kinds() {
        // Every list of up to seventeen items, with exactly enough room.
        for capacity in [0, 1, 2, 3, 4, 8] {
            for pushes in 0..=17 {
                let plan = Plan { kind, capacity, pushes, before: 0, room: 0 };
                play(&Plan { room: needed(&plan), ..plan });
            }
        }

        // A list of seventeen items in an arena with one byte too little for
        // each block it takes.
        for capacity in [0, 1, 2, 3, 4, 8] {
            let plan = Plan { kind, capacity, pushes: 17, before: 0, room: 0 };
            // A list that takes no byte cannot be given one byte too little.
            for taken in along(&plan).into_iter().filter(|taken| *taken > 0) {
                play(&Plan { room: taken - 1, ..plan });
            }
        }

        // Bytes handed out before the list is opened, so that its first block
        // does not start on the alignment of its items.
        for before in [1, 3, 5, 7] {
            for capacity in [0, 4] {
                for pushes in 0..=10 {
                    let plan = Plan { kind, capacity, pushes, before, room: 0 };
                    play(&Plan { room: needed(&plan), ..plan });
                }
            }
        }

        // The largest capacities a word can hold, in an arena with no room and
        // in one with room for a few items.
        let half = 1usize << (usize::BITS / 2);
        let limit = usize::MAX / kind.size.max(1);
        for capacity in [usize::MAX, usize::MAX - 1, half, isize::MAX as usize, limit, limit.saturating_add(1)] {
            for room in [0, 64] {
                play(&Plan { kind, capacity, pushes: 0, before: 0, room });
            }
        }
    }

    // Lists from a fixed seed, in arenas of every size around what they need.
    let kinds = kinds();
    let mut seed = 0x517c_c1b7_2722_0a95u64;
    let mut next = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 32) as usize % limit
    };
    for _ in 0..4_000 {
        let plan = Plan {
            kind: kinds[next(kinds.len())],
            capacity: next(10),
            pushes: next(21),
            before: next(8),
            room: 0,
        };
        // The bytes handed out first always fit; what is left over is drawn.
        let spare = needed(&plan) - plan.before;
        play(&Plan { room: plan.before + next(spare + 3), ..plan });
    }
    inuit_inaug::choose(inuit_inaug::Way::Built);
    cases
}
