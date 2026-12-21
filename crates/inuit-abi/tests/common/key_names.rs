//! The cases on which the names of the keys in Inauguration are compared with
//! the Rust, and the name the Rust gives for each of them.
//!
//! Two tests draw their cases from here, so they cannot drift apart:
//! `inauguration-key-names.rs` in this crate, which calls the library on this
//! Mac, and `inauguration-key-names-guest.rs`, which runs the code the compiler
//! writes for the guest.

use inuit_abi::{key_name, modifier_name};

/// What the memory a case lends starts with. A byte that still holds it was
/// not written.
pub const FILL: u8 = 0xa5;

/// No name is longer than this, in bytes.
pub const LONGEST: usize = 10;

/// How many bytes a case lends in all, which is more than any room it names.
pub const LENT: usize = 24;

/// One call. `modifier` says which of the two functions is compared.
pub struct Case {
    pub modifier: bool,
    pub code: u32,
    pub room: usize,
    /// The name the Rust gives, or `None`.
    pub name: Option<&'static str>,
}

impl Case {
    /// The name the Rust gives, as a length.
    pub fn len(&self) -> usize {
        self.name.map_or(0, str::len)
    }

    /// What the `LENT` bytes must hold after the call: the name, when the room
    /// holds it, and `FILL` everywhere else.
    pub fn written(&self) -> [u8; LENT] {
        let mut out = [FILL; LENT];
        if let Some(name) = self.name.filter(|_| self.room >= self.len()) {
            out[..name.len()].copy_from_slice(name.as_bytes());
        }
        out
    }
}

/// Calls `visit` with every case and says how many there were.
pub fn for_each(mut visit: impl FnMut(&Case)) -> usize {
    let mut cases = 0;
    let mut give = |is_modifier: bool, code: u32, room: usize| {
        let name = if is_modifier { modifier_name(code) } else { key_name(code) };
        visit(&Case { modifier: is_modifier, code, room, name });
        cases += 1;
    };

    // Every code of two bytes, with room for the longest name.
    for code in 0..=u32::from(u16::MAX) {
        give(false, code, LONGEST);
        give(true, code, LONGEST);
    }

    // Every room from none to more than the longest name, for names of every
    // length, for the two names longer than a word and for codes without one.
    let codes = [
        // No name, for either function or for one of them.
        0, 3, 57, 70, 73, 83, 87, 89, 224, 223, 40,
        // A name of one byte, two, three, four, five, six, seven, nine and ten.
        4, 29, 30, 39, 49, 58, 82, 43, 77, 69, 74, 80, 41, 44, 75, 42, 78, 226, 225, 71,
    ];
    for code in codes {
        for room in 0..=LONGEST + 1 {
            give(false, code, room);
            give(true, code, room);
        }
    }

    // Codes of more than two bytes: around powers of two and the largest.
    for code in [0x1_0000, 0x1_0004, 0x1_002a, 0x1_00e0, 0x7fff_ffff, 0x8000_0000, 0xffff_ff00, 0xffff_ffff] {
        give(false, code, LONGEST);
        give(true, code, LONGEST);
    }

    // Codes from a fixed seed.
    let mut seed = 0x517c_c1b7_2722_0a95u64;
    for _ in 0..50_000 {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        let code = seed as u32;
        let room = (seed >> 40) as usize % (LONGEST + 2);
        give(false, code, room);
        give(true, code, room);
    }
    cases
}
