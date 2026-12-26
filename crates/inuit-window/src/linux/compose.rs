use crate::{Input, Key};
use unicode_normalization::char::compose;

const ISO_LEVEL3_SHIFT: u32 = 0xfe03;
const MULTI_KEY: u32 = 0xff20;

#[derive(Default)]
pub(super) enum Pending {
    #[default]
    None,
    Accent(char, char),
    ControlAccent(char, char),
    Compose,
    First(char),
}

impl Pending {
    pub(super) fn reset(&mut self) {
        *self = Pending::None;
    }

    pub(super) fn key<F: super::host::WindowFrames + ?Sized>(&mut self, host: &mut super::Host<F>, code: u32, pressed: bool, mods: u32, sym: u32) {
        // AltGr selects a symbol level. It neither presses shortcut Alt nor
        // consumes a pending accent, even when mapped to a printing position.
        if sym == ISO_LEVEL3_SHIFT || (!pressed && sym == MULTI_KEY) {
            return;
        }
        // Both protocols keep physical positions for capture and shortcuts.
        let start = host.input.len();
        host.key(code, pressed, mods);
        if !pressed {
            return;
        }
        let command = matches!(host.input.get(start), Some(Input::Key(Key::Command(_))));
        if command || mods & (4 | 8 | 64) != 0 {
            self.reset();
            if F::ORIGIN && command && mods & 4 != 0 && sym != 0 {
                if matches!(sym, 0xfe50..=0xfe6f | 0xfe80..=0xfe8c | 0xfe90..=0xfe93) {
                    if !host.frames.linux_command(start, None) {
                        return;
                    }
                    // Consume the prefix before either seat arms repeat. The
                    // next text key still completes it after Control is up.
                    host.input.truncate(start);
                    self.feed(sym);
                    if let Pending::Accent(mark, spacing) = *self {
                        *self = Pending::ControlAccent(mark, spacing);
                    }
                } else if let Some(c) = xkb::Keysym(sym).to_char() {
                    host.frames.linux_command(start, Some(c));
                }
            }
            return;
        }
        if matches!(self, Pending::None)
            && sym <= 0x7e
            && matches!(host.input.get(start), Some(Input::Text(text)) if text.as_bytes() == [sym as u8])
        {
            return;
        }
        let pending = F::ORIGIN && !matches!(self, Pending::None);
        if let Some(text) = self.feed(sym) {
            host.input.truncate(start);
            if F::ORIGIN {
                host.frames.linux_press(start, code, sym, mods & 1 != 0, pending, text.is_empty());
            }
            if !text.is_empty() {
                host.input.push(Input::Text(text));
            }
        } else if matches!(host.input.get(start), Some(Input::Text(_))) {
            // A nonprinting symbol on a US letter position must not type that letter.
            host.input.truncate(start);
        }
    }

    // None leaves non-text events with the shared keyboard handler. An empty
    // string consumes a prefix or cancellation without editing the field.
    // Keep the ordinary path inlined when both window specializations link.
    #[cfg_attr(feature = "linux-key-origin", inline(always))]
    pub(super) fn feed(&mut self, sym: u32) -> Option<String> {
        match sym {
            MULTI_KEY => *self = Pending::Compose,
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
                if matches!(self, Pending::Accent(previous, _) if *previous == mark) {
                    self.reset();
                    return Some(spacing.into());
                }
                *self = Pending::Accent(mark, spacing);
            }
            0xff08 | 0xff1b if !matches!(self, Pending::None) => self.reset(),
            0xffe1..=0xffee => return None, // Shift may precede the next letter.
            _ => {
                let pending = std::mem::take(self);
                let ch = xkb::Keysym(sym).to_char().filter(|c| !c.is_control())?;
                match pending {
                    Pending::None => return Some(ch.into()),
                    Pending::Accent(_, spacing) | Pending::ControlAccent(_, spacing) if ch == ' ' => return Some(spacing.into()),
                    Pending::ControlAccent(mark, _) => {
                        // X11 Compose uses v for ü with the four Mandarin tones.
                        // Unmatched pairs keep the cancelling key, not a combining mark.
                        let base = match (mark, ch) {
                            ('\u{300}' | '\u{301}' | '\u{304}' | '\u{30c}', 'v') => 'ü',
                            ('\u{300}' | '\u{301}' | '\u{304}' | '\u{30c}', 'V') => 'Ü',
                            _ => ch,
                        };
                        return Some(compose(base, mark).unwrap_or(ch).into());
                    }
                    Pending::Accent(mark, _) => return Some(accented(ch, mark)),
                    Pending::Compose => *self = Pending::First(ch),
                    Pending::First(first) => {
                        return Some(match (first, ch) {
                            ('o', 'e') => "œ".into(),
                            ('O', 'E') => "Œ".into(),
                            ('a', 'e') => "æ".into(),
                            ('A', 'E') => "Æ".into(),
                            ('s', 's') => "ß".into(),
                            ('\'', c) => accented(c, '\u{301}'),
                            // Letter-first acute pairs in the X11 en_US.UTF-8 Compose table.
                            (c, '\'') if "aceijlnorsuyz".contains(c.to_ascii_lowercase()) => accented(c, '\u{301}'),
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
fn guest_latin_pairs_match_host_composition() {
    // Isolate composition from contextual substitutions such as dotless i.
    let mut bytes = include_bytes!("../../../../examples/fonts/Geist-Regular.ttf").to_vec();
    let gsub = bytes[12..].chunks_exact_mut(16).find(|entry| &entry[..4] == b"GSUB").unwrap();
    gsub[..4].copy_from_slice(b"NONE");
    let face = inuit_text::Face::new(&bytes, 0, 400).unwrap();
    let letters = ('A'..='Z').chain('a'..='z');
    for mark in '\u{300}'..='\u{36f}' {
        let known = letters.clone().any(|base| compose(base, mark).is_some());
        // Hit testing has no font. Layout admits a noncomposing mark in
        // this range only when the font has no glyph for it.
        let allow_missing = mark < '\u{340}';
        for base in letters.clone() {
            let expected = compose(base, mark);
            assert_eq!(inuit_text::canonical_latin_pair(base, mark), expected, "{base} {mark:?}");
            let plain = expected.filter(|&c| matches!(c, '\u{c0}'..='\u{17f}') || matches!(mark, '\u{301}' | '\u{327}' | '\u{328}'));
            assert_eq!(inuit_text::latin_pair(base, mark), plain, "{base} {mark:?}");
            let supported = if known {
                plain.is_some() || expected.is_none_or(|c| face.glyph(c) == 0)
            } else {
                allow_missing && face.glyph(mark) == 0
            };
            assert_eq!(inuit_text::field_pair_supported(Some(&face), base, mark), supported, "{base} {mark:?}");
            assert_eq!(inuit_text::field_pair_supported(None, base, mark), known || allow_missing, "{base} {mark:?}");
            // The composed character is a value in the row, never a base.
            if let Some(c) = expected {
                assert_eq!(inuit_text::canonical_latin_pair(c, mark), None, "{c} {mark:?}");
                assert!(!inuit_text::field_pair_supported(Some(&face), c, mark), "{c} {mark:?}");
            }
        }
    }
}
