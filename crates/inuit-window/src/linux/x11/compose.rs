use super::{Input, invalid, word};
use crate::Key;
use std::io::{self, Read};
use unicode_normalization::char::compose;

const MULTI_KEY: u32 = 0xff20;

#[derive(Default)]
enum Pending {
    #[default]
    None,
    Accent(char, char),
    Compose,
    First(char),
}

pub(super) struct Keyboard {
    keys: [u8; 2],
    symbols: [[u32; 2]; 256],
    pending: Pending,
}

impl Keyboard {
    pub(super) fn new(keys: [u8; 2]) -> Self {
        Self {
            keys,
            symbols: [[0; 2]; 256],
            pending: Pending::None,
        }
    }

    pub(super) fn mapping(
        &mut self,
        input: &mut impl Read,
        columns: u8,
        count: u32,
    ) -> io::Result<()> {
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
        self.pending = Pending::None;
    }

    pub(super) fn key(
        &mut self,
        host: &mut super::super::Host,
        code: u32,
        pressed: bool,
        mods: u32,
    ) {
        let [plain, shifted] = self.symbols[code as usize + 8];
        if !pressed && plain == MULTI_KEY {
            return;
        }
        // Capture and shortcuts use physical positions, just as on Wayland.
        let start = host.input.len();
        host.key(code, pressed, mods);
        if !pressed {
            return;
        }
        if matches!(host.input.get(start), Some(Input::Key(Key::Command(_))))
            || mods & (4 | 8 | 64) != 0
        {
            self.reset();
            return;
        }
        let caps = mods & 2 != 0 && (97..=122).contains(&plain) && shifted == plain - 32;
        let sym = if (mods & 1 != 0) ^ caps {
            shifted
        } else {
            plain
        };
        if matches!(self.pending, Pending::None)
            && sym <= 0x7e
            && matches!(host.input.get(start), Some(Input::Text(text)) if text.as_bytes() == [sym as u8])
        {
            return;
        }
        if let Some(text) = self.feed(sym) {
            host.input.truncate(start);
            if !text.is_empty() {
                host.input.push(Input::Text(text));
            }
        }
    }

    // None leaves non-text events with the shared keyboard handler. An empty
    // string consumes a prefix or cancellation without editing the field.
    fn feed(&mut self, sym: u32) -> Option<String> {
        match sym {
            MULTI_KEY => self.pending = Pending::Compose,
            0xfe50..=0xfe5c => {
                // X11 dead_grave through dead_ogonek, in keysym order.
                let (mark, spacing) = [
                    ('\u{300}', '`'),
                    ('\u{301}', '´'),
                    ('\u{302}', '^'),
                    ('\u{303}', '~'),
                    ('\u{304}', '¯'),
                    ('\u{306}', '˘'),
                    ('\u{307}', '˙'),
                    ('\u{308}', '¨'),
                    ('\u{30a}', '°'),
                    ('\u{30b}', '˝'),
                    ('\u{30c}', 'ˇ'),
                    ('\u{327}', '¸'),
                    ('\u{328}', '˛'),
                ][(sym - 0xfe50) as usize];
                if matches!(self.pending, Pending::Accent(previous, _) if previous == mark) {
                    self.reset();
                    return Some(spacing.into());
                }
                self.pending = Pending::Accent(mark, spacing);
            }
            0xff08 | 0xff1b if !matches!(self.pending, Pending::None) => self.reset(),
            0xffe1..=0xffee => return None, // Shift may precede the next letter.
            _ => {
                let pending = std::mem::take(&mut self.pending);
                let ch = match sym {
                    0x20..=0x7e | 0xa0..=0xff | 0x20ac => char::from_u32(sym)?,
                    0x01000100..=0x0110ffff => char::from_u32(sym & 0xffffff)?,
                    _ => return None,
                };
                match pending {
                    Pending::None => return Some(ch.into()),
                    Pending::Accent(_, spacing) if ch == ' ' => return Some(spacing.into()),
                    Pending::Accent(mark, _) => return Some(accented(ch, mark)),
                    Pending::Compose => self.pending = Pending::First(ch),
                    Pending::First(first) => {
                        return Some(match (first, ch) {
                            ('o', 'e') => "œ".into(),
                            ('O', 'E') => "Œ".into(),
                            ('a', 'e') => "æ".into(),
                            ('A', 'E') => "Æ".into(),
                            ('s', 's') => "ß".into(),
                            ('\'', c) => accented(c, '\u{301}'),
                            ('`', c) => accented(c, '\u{300}'),
                            ('"', c) => accented(c, '\u{308}'),
                            ('~', c) => accented(c, '\u{303}'),
                            ('^', c) => accented(c, '\u{302}'),
                            (',', c) => accented(c, '\u{327}'),
                            _ => String::new(),
                        });
                    }
                }
            }
        }
        Some(String::new())
    }
}

fn accented(base: char, mark: char) -> String {
    compose(base, mark).map_or_else(|| format!("{base}{mark}"), String::from)
}

#[test]
fn dead_keys_preserve_uncomposable_letters_and_reset_on_remap() {
    let mut keyboard = Keyboard::new([8, 8]);
    assert_eq!(keyboard.feed(0xfe51).as_deref(), Some(""));
    assert_eq!(keyboard.feed(0x71).as_deref(), Some("q\u{301}"));
    keyboard.feed(0xfe51);
    assert_eq!(keyboard.feed(0x20).as_deref(), Some("´"));
    keyboard.feed(0xfe51);
    assert!(keyboard.mapping(&mut &[][..], 2, 1).is_err());
    keyboard.mapping(&mut &[0; 8][..], 2, 2).unwrap();
    assert_eq!(keyboard.feed(0x65).as_deref(), Some("é"));
    keyboard.feed(0xfe51);
    keyboard.mapping(&mut &[97, 0, 0, 0, 65, 0, 0, 0][..], 2, 2).unwrap();
    assert_eq!(keyboard.feed(0x65).as_deref(), Some("e"));
}
