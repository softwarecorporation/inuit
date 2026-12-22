use super::{invalid, word};
use crate::linux::{Host, compose::Pending};
use std::io::{self, Read};

pub(super) struct Keyboard {
    keys: [u8; 2],
    symbols: [[u32; 2]; 256],
    pending: Pending,
}

impl Keyboard {
    pub(super) fn new(keys: [u8; 2]) -> Self {
        Self { keys, symbols: [[0; 2]; 256], pending: Pending::None }
    }

    pub(super) fn mapping(&mut self, input: &mut impl Read, columns: u8, count: u32) -> io::Result<()> {
        let [first, last] = self.keys;
        if columns == 0 || count != u32::from(last - first + 1) * u32::from(columns) {
            return Err(invalid("invalid X11 GetKeyboardMapping reply"));
        }
        let mut bytes = vec![0; count as usize * 4];
        input.read_exact(&mut bytes)?;
        // X11 may repeat the current map after the first key press.
        for (code, row) in (first..=last).zip(bytes.chunks_exact(usize::from(columns) * 4)) {
            let plain = word(row, 0);
            let shift = if columns > 1 { word(row, 4) } else { 0 };
            let symbols = [plain, if shift == 0 { plain } else { shift }];
            if self.symbols[usize::from(code)] != symbols {
                self.reset();
                self.symbols[usize::from(code)] = symbols;
            }
        }
        Ok(())
    }

    pub(super) fn reset(&mut self) {
        self.pending.reset();
    }

    pub(super) fn key(&mut self, host: &mut Host, code: u32, pressed: bool, mods: u32) {
        let [plain, shifted] = self.symbols[code as usize + 8];
        let caps = mods & 2 != 0 && (97..=122).contains(&plain) && shifted == plain - 32;
        let sym = if (mods & 1 != 0) ^ caps { shifted } else { plain };
        self.pending.key(host, code, pressed, mods, sym);
    }
}

#[test]
fn dead_keys_preserve_uncomposable_letters_and_reset_on_remap() {
    let mut keyboard = Keyboard::new([8, 8]);
    assert_eq!(keyboard.pending.feed(0xfe51).as_deref(), Some(""));
    assert_eq!(keyboard.pending.feed(0x71).as_deref(), Some("q\u{301}"));
    keyboard.pending.feed(0xfe51);
    assert_eq!(keyboard.pending.feed(0x20).as_deref(), Some("´"));
    keyboard.pending.feed(0xfe51);
    assert!(keyboard.mapping(&mut &[][..], 2, 1).is_err());
    keyboard.mapping(&mut &[0; 8][..], 2, 2).unwrap();
    assert_eq!(keyboard.pending.feed(0x65).as_deref(), Some("é"));
    keyboard.pending.feed(0xfe51);
    keyboard.mapping(&mut &[97, 0, 0, 0, 65, 0, 0, 0][..], 2, 2).unwrap();
    assert_eq!(keyboard.pending.feed(0x65).as_deref(), Some("e"));
}
