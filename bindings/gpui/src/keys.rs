use super::{App, Context, Div, Rc, SharedString, Window};
use inuit_core::edit::Move;
use inuit_window::{Input, Key};
use std::cell::Cell;

// A leaf owns its ID; siblings share their named ancestors. Compare the
// segments by value across renders, never by pointer or a joined string.
#[derive(Clone, PartialEq)]
pub(super) struct NamedPath {
    id: SharedString,
    parent: Option<Rc<NamedPath>>,
}

#[derive(Default)]
struct Focus {
    index: Cell<isize>,
    stop: Cell<bool>,
    path: Option<NamedPath>,
}

#[derive(Clone)]
pub struct FocusHandle(Rc<Focus>);

impl FocusHandle {
    pub fn tab_index(self, index: isize) -> Self {
        self.0.index.set(index);
        self
    }

    pub fn tab_stop(self, stop: bool) -> Self {
        self.0.stop.set(stop);
        self
    }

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
        if !handle.is_focused(self) {
            self.focus = Some(handle.clone());
            self.focus_changed = true;
        }
    }

    pub fn focus_next(&mut self) {
        self.advance(false);
    }

    pub fn focus_prev(&mut self) {
        self.advance(true);
    }

    fn advance(&mut self, reverse: bool) {
        let len = self.tabs.len();
        let current = self.tabs.iter().position(|h| h.is_focused(self));
        let start = if reverse {
            current.unwrap_or(len)
        } else {
            current.map_or(0, |i| i + 1)
        };
        let (before, after) = self.tabs.split_at(start);
        let mut order = after.iter().chain(before);
        let next = if reverse {
            order.rfind(|h| h.0.stop.get())
        } else {
            order.find(|h| h.0.stop.get())
        };
        if let Some(handle) = next.cloned() {
            self.focus(&handle);
        }
    }

    pub(super) fn update_tabs(
        &mut self,
        keys: &mut Keys,
        mut visit: impl FnMut(&str, Option<&Rc<NamedPath>>, bool),
    ) {
        // Layout registers indexed identities before prepaint skips hidden
        // descendants and paint excludes invisible divs from tab traversal.
        let indexed = self.focus.as_ref().filter(|h| h.0.path.is_some());
        if !keys.prepare(None, indexed, true, Some(&mut visit)) && indexed.is_some() {
            self.focus = None;
        }
        self.tabs.clear();
        if keys.collect_flat(&mut self.tabs) {
            self.tabs.sort_by_key(|h| h.0.index.get());
        } else {
            // Equal-index groups share a prefix, so their children can interleave.
            self.tabs.clear();
            let mut indices = Vec::new();
            let mut paths = Vec::new();
            keys.visit_paths(&mut Vec::new(), &mut |path, handle| {
                let start = indices.len();
                indices.extend_from_slice(path);
                paths.push((start..indices.len(), handle.clone()));
            });
            paths.sort_by(|a, b| indices[a.0.clone()].cmp(&indices[b.0.clone()]));
            self.tabs.extend(paths.into_iter().map(|(_, h)| h));
        }
    }
}

impl<T> Context<T> {
    pub fn focus_handle(&self) -> FocusHandle {
        FocusHandle(Rc::default())
    }

    pub fn stop_propagation(&mut self) {
        self.stopped = true;
    }
}

impl App {
    pub fn focus_handle(&self) -> FocusHandle {
        FocusHandle(Rc::default())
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
    pub(super) focus: Option<FocusHandle>,
    pub(super) id: Option<SharedString>,
    pub(super) hidden: bool,
    pub(super) clickable: bool,
    pub(super) disabled: bool,
    tab: Option<(isize, bool)>,
    group: bool,
    capture: Vec<Handler>,
    handlers: Vec<Handler>,
    pub invisible: bool,
    // Hidden divs retain a key route but occupy no layout slot.
    pub children: Vec<(Option<usize>, Keys)>,
}

impl Div {
    pub fn tab_group(mut self) -> Self {
        self.keys.group = true;
        self
    }

    pub fn tab_index(mut self, index: isize) -> Self {
        self.keys.tab = Some((index, true));
        self
    }

    pub fn tab_stop(mut self, stop: bool) -> Self {
        if let Some((_, enabled)) = &mut self.keys.tab {
            *enabled = stop;
        }
        self
    }

    pub fn track_focus(mut self, handle: &FocusHandle) -> Self {
        self.keys.focus = Some(handle.clone());
        self
    }

    pub fn capture_key_down(
        mut self,
        f: impl Fn(&KeyDownEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.keys.capture.push(Box::new(f));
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

// Borrow the search stack until we reach the focused div. Only then can we
// run captures from the root without visiting unrelated branches again.
struct Capture<'a> {
    parent: Option<&'a Capture<'a>>,
    listeners: &'a [Handler],
}

impl Capture<'_> {
    fn run(&self, event: &KeyDownEvent, window: &mut Window, app: &mut App) {
        if let Some(parent) = self.parent {
            parent.run(event, window, app);
        }
        for listener in self.listeners {
            if app.stopped {
                break;
            }
            listener(event, window, app);
        }
    }
}

impl Keys {
    fn prepare(
        &mut self,
        parent: Option<&Rc<NamedPath>>,
        focused: Option<&FocusHandle>,
        visible: bool,
        mut visit: Option<&mut impl FnMut(&str, Option<&Rc<NamedPath>>, bool)>,
    ) -> bool {
        if self.disabled {
            visit = None;
        }
        let visible = visible && !self.hidden && !self.invisible;
        let mut present = false;
        let mut branch = None;
        if let Some(id) = self.id.take() {
            if let Some(visit) = visit.as_mut() {
                visit(&id, parent, visible && self.clickable);
            }
            let path = NamedPath {
                id,
                parent: parent.cloned(),
            };
            let current = focused.filter(|h| h.0.path.as_ref() == Some(&path));
            present = current.is_some();
            if let Some((index, stop)) = self.tab
                && self.focus.is_none()
            {
                let handle = current.cloned().unwrap_or_else(|| {
                    FocusHandle(Rc::new(Focus {
                        path: Some(path.clone()),
                        ..Focus::default()
                    }))
                });
                self.focus = Some(handle.tab_index(index).tab_stop(stop));
            }
            if !self.children.is_empty() {
                branch = Some(Rc::new(path));
            }
        }
        self.children.retain_mut(|(_, child)| {
            present |= child.prepare(
                branch.as_ref().or(parent),
                focused,
                visible,
                visit.as_deref_mut(),
            );
            !self.hidden && !child.is_empty()
        });
        if self.children.is_empty() {
            self.children = Vec::new();
        }
        present
    }

    // Keep the common ungrouped case on the window's reusable handle buffer.
    fn collect_flat(&self, tabs: &mut Vec<FocusHandle>) -> bool {
        if self.invisible {
            return true;
        }
        if self.group {
            return false;
        }
        if let Some(handle) = &self.focus {
            tabs.push(handle.clone());
        }
        self.children
            .iter()
            .all(|(_, child)| child.collect_flat(tabs))
    }

    fn visit_paths(&self, prefix: &mut Vec<isize>, visit: &mut impl FnMut(&[isize], &FocusHandle)) {
        if self.invisible {
            return;
        }
        // The group's own handle belongs to its parent order. Only descendants
        // inherit the group index, even when the group has no focusable ID.
        if let Some(handle) = &self.focus {
            prefix.push(handle.0.index.get());
            visit(prefix, handle);
            prefix.pop();
        }
        if self.group {
            prefix.push(self.tab.map_or(0, |(index, _)| index));
        }
        for (_, child) in &self.children {
            child.visit_paths(prefix, visit);
        }
        if self.group {
            prefix.pop();
        }
    }

    fn has_local_route(&self) -> bool {
        self.focus.is_some() || !self.capture.is_empty() || !self.handlers.is_empty()
    }

    // Before prepare, an indexed ID still needs its handle and hidden
    // descendants and bare IDs have not yet left the key tree.
    pub(super) fn will_route(&self) -> bool {
        self.has_local_route()
            || (self.id.is_some() && self.tab.is_some())
            || (!self.hidden && self.children.iter().any(|(_, child)| child.will_route()))
    }

    pub fn is_empty(&self) -> bool {
        !self.has_local_route() && self.children.is_empty()
    }

    #[cfg(target_os = "macos")]
    pub(super) fn has_listeners(&self) -> bool {
        if self.invisible {
            return false;
        }
        !self.capture.is_empty()
            || !self.handlers.is_empty()
            || self.children.iter().any(|(_, child)| child.has_listeners())
    }

    pub fn dispatch(&self, event: &KeyDownEvent, window: &mut Window, app: &mut App) -> bool {
        self.route(event, window, app, None)
    }

    // Only this div's own bounds qualify it for pointer focus. The hit walk
    // tests ancestors separately, including when a child overflows.
    pub fn hit(&self, frame: &inuit::Frame<'_>, index: u32) -> Option<&Self> {
        if index == 0 || self.invisible {
            return None;
        }
        let nodes = frame.screen.nodes;
        let parent = nodes[index as usize].parent;
        if parent == 0 {
            return Some(self);
        }
        let ancestor = self.hit(frame, parent)?;
        let slot = (index - nodes[parent as usize].first_child) as usize;
        ancestor
            .children
            .iter()
            .find(|(i, child)| *i == Some(slot) && !child.invisible)
            .map(|(_, child)| child)
    }

    fn contains_focus(&self, window: &Window) -> bool {
        self.focus.as_ref().is_some_and(|h| h.is_focused(window))
            || self
                .children
                .iter()
                .any(|(_, child)| child.contains_focus(window))
    }

    fn route(
        &self,
        event: &KeyDownEvent,
        window: &mut Window,
        app: &mut App,
        parent: Option<&Capture<'_>>,
    ) -> bool {
        // Focus is recorded in prepaint. Only visible ancestors install listeners.
        if self.invisible {
            if !self.contains_focus(window) {
                return false;
            }
            if let Some(parent) = parent {
                parent.run(event, window, app);
            }
            return true;
        }
        let capture = Capture {
            parent,
            listeners: &self.capture,
        };
        let route = if self.capture.is_empty() {
            parent
        } else {
            Some(&capture)
        };
        if self.focus.as_ref().is_some_and(|h| h.is_focused(window)) {
            if let Some(route) = route {
                route.run(event, window, app);
            }
        } else if !self
            .children
            .iter()
            .any(|(_, child)| child.route(event, window, app, route))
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
