use crate::{Chord, Input, Key, Move};
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::ScreenToClient,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Default)]
pub(super) struct Events {
    pub input: Vec<Input>,
    pub repeats: Vec<usize>,
}

// Previous key state, independent of the coalesced count in the low word.
pub(super) const PREVIOUS_DOWN: isize = 1 << 30;

impl Events {
    fn key(&mut self, msg: &MSG, key: Key) {
        if matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN) && msg.lParam & PREVIOUS_DOWN != 0 {
            self.repeats.push(self.input.len());
        }
        self.input.push(Input::Key(key));
    }

    // Returning true suppresses TranslateMessage, so a captured key or a
    // shortcut cannot also insert text. Alt+F4 stays with DefWindowProc.
    pub fn consume(&mut self, msg: &MSG, capture: Option<&Cell<bool>>) -> bool {
        let x = msg.lParam as i16 as f32;
        let y = (msg.lParam >> 16) as i16 as f32;
        let vk = msg.wParam as u16;
        // SAFETY: the message is for this thread's live window. USER32
        // copies the tracking request and writes only to the local point.
        unsafe {
            let event = match msg.message {
                WM_LBUTTONDOWN => {
                    SetCapture(msg.hwnd);
                    Input::PressDown(x, y)
                }
                WM_LBUTTONUP => {
                    ReleaseCapture();
                    Input::PressUp(x, y)
                }
                WM_MOUSEMOVE => {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: msg.hwnd,
                        dwHoverTime: 0,
                    });
                    if msg.wParam & 1 != 0 {
                        Input::Drag(x, y)
                    } else {
                        Input::Hover(Some((x, y)))
                    }
                }
                0x02a3 => Input::Hover(None), // WM_MOUSELEAVE
                WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                    let mut p = POINT {
                        x: x as i32,
                        y: y as i32,
                    };
                    if ScreenToClient(msg.hwnd, &mut p) == 0 {
                        return false;
                    }
                    let delta = (msg.wParam >> 16) as i16 as f32 * 40. / 120.;
                    let (dx, dy) = if msg.message == WM_MOUSEWHEEL {
                        (0., -delta)
                    } else {
                        (delta, 0.)
                    };
                    Input::Scroll {
                        x: p.x as f32,
                        y: p.y as f32,
                        dx,
                        dy,
                    }
                }
                WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP => {
                    let down = matches!(msg.message, WM_KEYDOWN | WM_SYSKEYDOWN);
                    let modifier = match vk {
                        VK_SHIFT => Some("shift"),
                        VK_CONTROL => Some("ctrl"),
                        VK_MENU => Some("alt"),
                        VK_LWIN | VK_RWIN => Some("cmd"),
                        VK_CAPITAL => Some("caps-lock"),
                        _ => None,
                    };
                    if let Some(modifier) = modifier {
                        let pressed = if vk == VK_CAPITAL {
                            GetKeyState(VK_CAPITAL.into()) & 1 != 0
                        } else {
                            down
                        };
                        self.key(msg, Key::Modifier { modifier, pressed });
                        return false;
                    }
                    if !down {
                        return false;
                    }
                    let ctrl = GetKeyState(VK_CONTROL.into()) < 0;
                    let shift = GetKeyState(VK_SHIFT.into()) < 0;
                    let alt = GetKeyState(VK_MENU.into()) < 0;
                    let captured = capture.is_some_and(|flag| flag.replace(false));
                    if !captured && (alt || msg.message == WM_SYSKEYDOWN) {
                        return false;
                    }
                    if !captured && (!ctrl || vk == VK_A) {
                        let key = match vk {
                            VK_RETURN => Key::Enter,
                            VK_ESCAPE => Key::Escape,
                            VK_TAB if shift => Key::BackTab,
                            VK_TAB => Key::Tab,
                            VK_UP => Key::Up,
                            VK_DOWN => Key::Down,
                            VK_BACK => Key::Backspace,
                            VK_DELETE => Key::Delete,
                            VK_LEFT => Key::Move {
                                to: Move::Backward,
                                extend: shift,
                            },
                            VK_RIGHT => Key::Move {
                                to: Move::Forward,
                                extend: shift,
                            },
                            VK_HOME => Key::Move {
                                to: Move::Start,
                                extend: shift,
                            },
                            VK_END => Key::Move {
                                to: Move::End,
                                extend: shift,
                            },
                            VK_A if ctrl => Key::SelectAll,
                            _ => return false,
                        };
                        self.key(msg, key);
                    } else {
                        let name = match vk {
                            VK_A..=VK_Z | VK_0..=VK_9 => (vk as u8 as char).to_string(),
                            VK_F1..=VK_F24 => format!("f{}", vk - VK_F1 + 1),
                            VK_SPACE => "space".into(),
                            VK_RETURN => "enter".into(),
                            VK_ESCAPE => "escape".into(),
                            VK_TAB => "tab".into(),
                            VK_UP => "up".into(),
                            VK_DOWN => "down".into(),
                            VK_LEFT => "left".into(),
                            VK_RIGHT => "right".into(),
                            VK_HOME => "home".into(),
                            VK_END => "end".into(),
                            VK_BACK => "backspace".into(),
                            VK_DELETE => "delete".into(),
                            _ => format!("vk-{vk}"),
                        };
                        self.key(
                            msg,
                            Key::Command(Chord {
                                name: Key::chord(&name, ctrl, alt, shift, false),
                                physical: None,
                            }),
                        );
                    }
                    return true;
                }
                _ => return false,
            };
            self.input.push(event);
        }
        true
    }
}

#[test]
fn releases_and_untranslated_keys_do_not_mark_the_next_input() {
    let mut events = Events::default();
    let capture = Cell::new(false);
    let mut msg = MSG {
        message: WM_SYSKEYDOWN,
        wParam: VK_Q.into(),
        lParam: PREVIOUS_DOWN | 3,
        ..Default::default()
    };
    assert!(!events.consume(&msg, Some(&capture)));
    msg.wParam = VK_MENU.into();
    assert!(!events.consume(&msg, None));
    msg.message = WM_SYSKEYUP;
    assert!(!events.consume(&msg, None));
    msg.message = WM_SYSKEYDOWN;
    msg.wParam = VK_Q.into();
    capture.set(true);
    assert!(events.consume(&msg, Some(&capture)));
    assert!(matches!(
        &events.input[..],
        [
            Input::Key(Key::Modifier { pressed: true, .. }),
            Input::Key(Key::Modifier { pressed: false, .. }),
            Input::Key(Key::Command(_))
        ]
    ));
    assert_eq!(events.repeats, [0, 2]);
}

#[test]
fn altgr_leaves_the_printable_key_for_translation() {
    let mut events = Events::default();
    let msg = MSG {
        message: WM_KEYDOWN,
        wParam: VK_Q.into(),
        ..Default::default()
    };
    // SAFETY: USER32 reads and writes 256 bytes for this test thread only.
    unsafe {
        let mut saved = [0; 256];
        assert_ne!(GetKeyboardState(saved.as_mut_ptr()), 0);
        let mut keys = [0; 256];
        keys[VK_CONTROL as usize] = 0x80;
        assert_ne!(SetKeyboardState(keys.as_ptr()), 0);
        let shortcut = Events::default().consume(&msg, None);
        keys[VK_MENU as usize] = 0x80;
        keys[VK_RMENU as usize] = 0x80;
        assert_ne!(SetKeyboardState(keys.as_ptr()), 0);
        let consumed = events.consume(&msg, None);
        assert_ne!(SetKeyboardState(saved.as_ptr()), 0);
        assert!(shortcut);
        assert!(!consumed && events.input.is_empty());
    }
}
