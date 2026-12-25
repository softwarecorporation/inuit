use super::{App, Context, Div, Rc, Window};
use inuit_core::edit::Move;
use inuit_window::{Input, Key};

#[derive(Clone)]
pub struct FocusHandle(Rc<()>);

impl FocusHandle {
    pub fn focus(&self, window: &mut Window) {
        window.focus(self);
    }

    pub fn is_focused(&self, window: &Window) -> bool {
        window
            .focus
            .as_ref()
            .is_some_and(|h| Rc::ptr_eq(&self.0, &h.0))
    }
}

impl Window {
    pub fn focus(&mut self, handle: &FocusHandle) {
        self.focus = Some(handle.clone());
    }
}

impl<T> Context<T> {
    pub fn focus_handle(&self) -> FocusHandle {
        FocusHandle(Rc::new(()))
    }

    pub fn stop_propagation(&mut self) {
        self.stopped = true;
    }
}

impl App {
    pub fn focus_handle(&self) -> FocusHandle {
        FocusHandle(Rc::new(()))
    }

    pub fn stop_propagation(&mut self) {
        self.stopped = true;
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Modifiers {
    pub control: bool,
    pub alt: bool,
    pub shift: bool,
    pub platform: bool,
    pub function: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keystroke {
    pub modifiers: Modifiers,
    pub key: String,
    pub key_char: Option<String>,
}

#[derive(Clone, Debug)]
pub struct KeyDownEvent {
    pub keystroke: Keystroke,
    pub is_held: bool,
}

impl KeyDownEvent {
    pub(super) fn from_input(input: &Input, shift: &mut bool) -> Option<Self> {
        let mut modifiers = Modifiers {
            shift: *shift,
            ..Modifiers::default()
        };
        let mut key_char = None;
        let key = match input {
            Input::Text(text) if text.len() == 1 && !text.as_bytes()[0].is_ascii_control() => {
                key_char = Some(text.clone());
                // GPUI reports the resulting symbol for Shift+1, but Shift+Space
                // keeps the modifier on the named key.
                modifiers.shift =
                    text.as_bytes()[0].is_ascii_uppercase() || (text == " " && *shift);
                if text == " " {
                    "space".into()
                } else {
                    text.to_ascii_lowercase()
                }
            }
            Input::Key(key) => match key {
                Key::Enter => "enter",
                Key::Escape => "escape",
                Key::Backspace => "backspace",
                Key::Delete => "delete",
                Key::Up => "up",
                Key::Down => "down",
                Key::Tab | Key::BackTab => {
                    modifiers.shift = *key == Key::BackTab;
                    "tab"
                }
                Key::Move { to, extend } => {
                    modifiers.shift = *extend;
                    match to {
                        Move::Backward => "left",
                        Move::Forward => "right",
                        Move::Start => "home",
                        Move::End => "end",
                    }
                }
                Key::Command(chord) => {
                    modifiers.shift = false;
                    let mut name = chord.name.as_str();
                    while let Some((prefix, rest)) = name.split_once('+') {
                        match prefix {
                            "ctrl" => modifiers.control = true,
                            "alt" => modifiers.alt = true,
                            "shift" => modifiers.shift = true,
                            "cmd" => modifiers.platform = true,
                            _ => break,
                        }
                        name = rest;
                    }
                    name
                }
                Key::Modifier {
                    modifier: "shift",
                    pressed,
                } => {
                    *shift = *pressed;
                    return None;
                }
                // Ctrl+A also emits a selection edit. It isn't a second key.
                Key::SelectAll | Key::Modifier { .. } => return None,
            }
            .to_owned(),
            _ => return None,
        };
        Some(Self {
            keystroke: Keystroke {
                key,
                key_char,
                modifiers,
            },
            is_held: false,
        })
    }
}

type Handler = Box<dyn Fn(&KeyDownEvent, &mut Window, &mut App)>;

#[derive(Default)]
pub(super) struct Keys {
    focus: Option<FocusHandle>,
    handlers: Vec<Handler>,
    pub children: Vec<Keys>,
}

impl Div {
    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.keys.focus = Some(handle.clone());
        self
    }

    pub fn on_key_down(
        mut self,
        f: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.keys.handlers.push(Box::new(f));
        self
    }
}

impl Keys {
    pub fn is_empty(&self) -> bool {
        self.focus.is_none() && self.handlers.is_empty() && self.children.is_empty()
    }

    // Resolve the target once. A listener moving focus changes the next key's route.
    pub fn dispatch(&self, event: &KeyDownEvent, window: &mut Window, app: &mut App) -> bool {
        if !self.focus.as_ref().is_some_and(|h| h.is_focused(window))
            && !self
                .children
                .iter()
                .any(|child| child.dispatch(event, window, app))
        {
            return false;
        }
        for listener in &self.handlers {
            if app.stopped {
                break;
            }
            listener(event, window, app);
        }
        true
    }
}
