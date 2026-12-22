use crate::{Chord, Input, Key, Move};
use std::cell::Cell;

// Both seats use evdev positions and the conventional XKB core modifier bits.
pub(super) fn key(out: &mut Vec<Input>, code: u32, pressed: bool, mods: u32, capture: Option<&Cell<bool>>) {
    let modifier = match code {
        42 | 54 => "shift",
        29 | 97 => "ctrl",
        56 | 100 => "alt",
        125 | 126 => "cmd",
        58 => "caps-lock",
        _ => "",
    };
    if !modifier.is_empty() {
        if code != 58 || pressed {
            out.push(Input::Key(Key::Modifier { modifier, pressed: if code == 58 { mods & 2 == 0 } else { pressed } }));
        }
        return;
    }
    if !pressed {
        return;
    }
    let shift = mods & 1 != 0;
    let movement = |to| Key::Move { to, extend: shift };
    let (name, input) = match code {
        1 => ("escape", Key::Escape),
        14 => ("backspace", Key::Backspace),
        15 => ("tab", if shift { Key::BackTab } else { Key::Tab }),
        28 | 96 => ("enter", Key::Enter),
        102 => ("home", movement(Move::Start)),
        107 => ("end", movement(Move::End)),
        103 => ("up", Key::Up),
        108 => ("down", Key::Down),
        105 => ("left", movement(Move::Backward)),
        106 => ("right", movement(Move::Forward)),
        111 => ("delete", Key::Delete),
        _ => {
            for (start, plain, shifted) in [
                (2, "1234567890-=", "!@#$%^&*()_+"),
                (16, "qwertyuiop[]", "QWERTYUIOP{}"),
                (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"),
                (43, "\\zxcvbnm,./", "|ZXCVBNM<>?"),
                (57, " ", " "),
            ] {
                let i = code.wrapping_sub(start) as usize;
                if let Some(&byte) = plain.as_bytes().get(i) {
                    let upper = shift ^ (mods & 2 != 0 && byte.is_ascii_lowercase());
                    let name = if code == 57 { "space" } else { &plain[i..i + 1] };
                    let text = if upper { shifted } else { plain };
                    return emit(out, name, Input::Text(text[i..i + 1].into()), mods, capture);
                }
            }
            return;
        }
    };
    emit(out, name, Input::Key(input), mods, capture);
}

fn emit(out: &mut Vec<Input>, name: &str, input: Input, mods: u32, capture: Option<&Cell<bool>>) {
    let captured = capture.is_some_and(|flag| flag.replace(false));
    if captured || mods & (4 | 8 | 64) != 0 {
        let chord = Key::chord(name, mods & 4 != 0, mods & 8 != 0, mods & 1 != 0, mods & 64 != 0);
        let select = !captured && chord == "ctrl+a";
        out.push(Input::Key(Key::Command(Chord::named(chord))));
        if select {
            out.push(Input::Key(Key::SelectAll));
        }
    } else {
        out.push(input);
    }
}

#[test]
fn evdev_capture_does_not_swallow_the_next_character() {
    let mut out = vec![];
    let capture = Cell::new(true);
    for code in [42, 37, 37, 15, 105] {
        key(&mut out, code, true, 1, Some(&capture));
    }
    assert_eq!(
        out,
        [
            Input::Key(Key::Modifier { modifier: "shift", pressed: true }),
            Input::Key(Key::Command(Chord::named("shift+k"))),
            Input::Text("K".into()),
            Input::Key(Key::BackTab),
            Input::Key(Key::Move { to: Move::Backward, extend: true })
        ]
    );
}
