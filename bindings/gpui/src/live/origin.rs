use super::{KeyDownEvent, Keystroke, Modifiers};
use std::collections::VecDeque;
use xkb::{
    Keysym,
    compose::{Paths, State, Status, Table},
};

#[derive(Default)]
pub(super) struct Keyboard {
    compose: Option<State>,
    repeating: Option<KeyDownEvent>,
    pub(super) queued: VecDeque<(usize, KeyDownEvent)>,
}

impl Keyboard {
    pub fn take_prefix(&mut self, index: usize) -> Option<KeyDownEvent> {
        self.queued
            .pop_front_if(|(i, e)| *i == index && e.keystroke.key_char.is_none())
            .map(|(_, e)| e)
    }

    pub fn take(&mut self, index: usize, wayland: bool, repeat: bool) -> Option<KeyDownEvent> {
        let event = self
            .queued
            .pop_front_if(|(i, _)| *i == index)
            .map(|(_, e)| e);
        if wayland {
            // The Wayland timer repeats the original stroke, even when Inuit
            // now edits plain 'e'. X11 instead sends a fresh physical press.
            if repeat {
                return self.repeating.clone().or(event);
            }
            self.repeating = event.clone();
        }
        event
    }

    pub fn press(
        &mut self,
        index: usize,
        evdev: u32,
        keysym: u32,
        mut shift: bool,
        pending: bool,
        prefix: bool,
    ) {
        let sym = Keysym(keysym);
        let mut key_char = if prefix {
            None
        } else {
            sym.to_char().map(|c| c.to_string())
        };
        let mut composed = None;
        if prefix || pending {
            let state = self.compose.get_or_insert_with(|| {
                let paths = Paths::from_env();
                let locale = std::env::var("LC_CTYPE").unwrap_or_else(|_| "C".into());
                State::new(
                    Table::from_locale(&locale, &paths)
                        .or_else(|_| Table::from_locale("C", &paths))
                        .unwrap_or_default(),
                )
            });
            if !pending {
                state.reset();
            }
            if state.feed(sym) == Status::Cancelled {
                state.feed(sym);
            }
            if state.status() == Status::Composed && !prefix {
                key_char = Some(state.utf8());
                if state.keysym() != Keysym::NO_SYMBOL {
                    composed = Some(state.keysym().name());
                }
            }
        } else if keysym <= 0x7e {
            return;
        }
        let key = if let Some(name) = composed {
            name
        } else if keysym == 0xff1b {
            "escape".into()
        } else if keysym == 0xff08 {
            "backspace".into()
        } else if keysym == 0x20 {
            "space".into()
        } else if let Some(c) = sym.to_char().filter(char::is_ascii_graphic) {
            c.to_ascii_lowercase().to_string()
        } else {
            // GPUI 0.2.2 falls back to US positions on the letter rows.
            let position = match evdev {
                16..=27 => Some((16, b"qwertyuiop[]".as_slice(), b"qwertyuiop{}".as_slice())),
                30..=41 => Some((30, b"asdfghjkl;'`".as_slice(), b"asdfghjkl:\"~".as_slice())),
                43..=53 => Some((43, b"\\zxcvbnm,./".as_slice(), b"|zxcvbnm><?".as_slice())),
                _ => None,
            };
            if let Some((start, plain, shifted)) = position {
                let ch = (if shift { shifted } else { plain })[(evdev - start) as usize] as char;
                shift &= ch.is_ascii_alphabetic();
                ch.to_string()
            } else {
                let mut name = sym.name();
                name.make_ascii_lowercase();
                name
            }
        };
        self.queued.push_back((
            index,
            KeyDownEvent {
                keystroke: Keystroke {
                    key,
                    key_char,
                    modifiers: Modifiers {
                        shift,
                        ..Default::default()
                    },
                },
                is_held: false,
            },
        ));
    }
}

#[test]
fn physical_and_composed_keys_keep_different_names() {
    let mut keyboard = Keyboard {
        compose: Some(State::new(Table::parse(
            "<dead_diaeresis> <o> : \"ö\" odiaeresis\n",
        ))),
        ..Default::default()
    };
    keyboard.press(0, 39, 0xf6, false, false, false);
    keyboard.press(1, 26, 0xfe57, true, false, true);
    keyboard.press(1, 24, 0x6f, false, true, false);
    assert_eq!(keyboard.take(0, false, false).unwrap().keystroke.key, ";");
    assert_eq!(keyboard.take_prefix(1).unwrap().keystroke.key, "{");
    assert_eq!(
        keyboard.take(1, true, false).unwrap().keystroke.key,
        "odiaeresis"
    );
    assert_eq!(
        keyboard.take(2, true, true).unwrap().keystroke.key,
        "odiaeresis"
    );
    assert!(keyboard.take(3, true, false).is_none());
}

#[test]
fn locale_results_override_the_hosts_accent_edit() {
    let mut keyboard = Keyboard {
        compose: Some(State::new(Table::parse(
            "<dead_acute> <j> : \"j\u{301}\"\n<dead_acute> <s> : \"ś\" U015B\n<dead_acute> <space> : \"'\" apostrophe\n",
        ))),
        ..Default::default()
    };
    for (code, ch, name, text) in [
        (16, 'q', "q", "q"),
        (36, 'j', "j", "j\u{301}"),
        (31, 's', "U015B", "ś"),
        (57, ' ', "apostrophe", "'"),
    ] {
        keyboard.press(0, 13, 0xfe51, false, false, true);
        keyboard.press(0, code, ch as u32, false, true, false);
        assert_eq!(keyboard.take_prefix(0).unwrap().keystroke.key, "dead_acute");
        let stroke = keyboard.take(0, false, false).unwrap().keystroke;
        assert_eq!(stroke.key, name);
        assert_eq!(stroke.key_char.as_deref(), Some(text));
    }
    keyboard.compose = Some(State::new(Table::default()));
    keyboard.press(0, 13, 0xfe51, false, false, true);
    keyboard.press(0, 18, 0x65, false, true, false);
    assert!(keyboard.take_prefix(0).is_some());
    assert_eq!(
        keyboard
            .take(0, false, false)
            .unwrap()
            .keystroke
            .key_char
            .as_deref(),
        Some("e")
    );
}
