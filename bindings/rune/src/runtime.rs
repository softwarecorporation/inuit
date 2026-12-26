use super::{
    AppSpec, Cx, Env, FocusOrder, Key, KeyEvent, KeyHandler, Mods, OnKey, ParentId, PhantomData,
    Press, Tx, Value, View, json,
};
use inuit::{Frame, Host, Input};
use inuit_core::{edit::Move, math::Rect};
use std::fs;

// The chord names the US position. Live Control presses also carry the XKB symbol.
#[cfg(target_os = "linux")]
fn linux_shortcut(mut name: &str, symbol: Option<char>) -> Option<KeyEvent> {
    let mut mods = Mods::NONE;
    while let Some((prefix, rest)) = name.split_once('+') {
        match prefix {
            "ctrl" => mods.ctrl = true,
            "alt" => mods.alt = true,
            "shift" => mods.shift = true,
            "cmd" => mods.logo = true, // Inuit calls Super cmd, Rune calls Ctrl primary.
            _ => return None,
        }
        name = rest;
    }
    mods.cmd = mods.ctrl;
    let key = match name {
        "enter" => Key::Enter,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "escape" => Key::Escape,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "home" => Key::Home,
        "end" => Key::End,
        "tab" => Key::Tab,
        "space" => Key::Text(" ".into()),
        _ if name.len() == 1 => {
            let mut c = name.as_bytes()[0] as char;
            if let Some(logical) = symbol {
                // Non-ASCII commands use the unshifted US position, even with Shift.
                if logical.is_ascii_graphic() {
                    c = logical;
                }
            } else if mods.shift {
                c = match "`1234567890-=[]\\;',./".find(c) {
                    Some(i) => b"~!@#$%^&*()_+{}|:\"<>?"[i] as char,
                    None => c.to_ascii_uppercase(),
                };
            }
            if mods.cmd {
                Key::Command(c.to_ascii_lowercase())
            } else {
                Key::Text(c.to_string())
            }
        }
        _ => return None,
    };
    Some(KeyEvent { key, mods })
}

enum Pending {
    Focus(Option<usize>),
    Press(usize),
    Key(KeyEvent, Tx),
}

struct HeldActivation {
    key: Key,
    target: Option<(String, Option<u32>)>,
    parents: Vec<ParentId>,
}

impl HeldActivation {
    fn matches_focus(&self, order: &FocusOrder, focused: Option<usize>) -> bool {
        match (&self.target, focused) {
            (None, None) => true,
            (Some((id, position)), Some(i)) => {
                let target = &order.targets[i];
                target.id == *id
                    && target.positional.then_some(target.position) == *position
                    && order.parents(i).map(|s| &s.id).eq(&self.parents)
            }
            _ => false,
        }
    }
}

pub struct Runtime<S> {
    pub state: S,
    pub on_key: Option<OnKey<S>>,
    view: View<S>,
    cx: Cx<S>,
    viewport: (f32, f32),
    host: Host,
    ir: Vec<u8>,
    dirty: bool,
    handlers: Vec<(Option<String>, Press)>,
    order: FocusOrder,
    keys: Vec<KeyHandler>,
    preview_path: Vec<usize>,
    focused: Option<usize>,
    activation: Option<Box<HeldActivation>>,
    centers: Vec<(String, (f32, f32))>,
    down: Option<(usize, f32, f32)>,
    shift: bool,
    #[cfg(target_os = "linux")]
    commands: Vec<(usize, char)>,
    queued: Vec<Pending>,
}

impl<S: 'static> Runtime<S> {
    pub fn new(state: S, view: View<S>, viewport: (f32, f32), env: Env) -> Self {
        let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
        Self {
            state,
            on_key: None,
            view,
            viewport,
            cx: Cx {
                env,
                state: PhantomData,
            },
            host: Host::from_font(font, 0).expect("cannot load Geist"),
            ir: vec![],
            dirty: true,
            handlers: vec![],
            order: FocusOrder::default(),
            keys: vec![],
            preview_path: vec![],
            focused: None,
            activation: None,
            centers: vec![],
            down: None,
            shift: false,
            #[cfg(target_os = "linux")]
            commands: vec![],
            queued: vec![],
        }
    }

    pub fn env(&self) -> Env {
        self.cx.env
    }

    pub fn set_system_dark(&mut self, dark: bool) {
        if self.cx.env.system_dark != dark {
            self.cx.env.system_dark = dark;
            self.dirty = true;
        }
    }

    pub fn find(&self, key: &str) -> Option<(f32, f32)> {
        self.centers
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, xy)| *xy)
    }

    fn layout<'a>(
        host: &'a mut Host,
        ir: &'a [u8],
        viewport: (f32, f32),
        env: Env,
    ) -> Result<Frame<'a>, String> {
        host.frame(
            ir,
            if env.system_dark {
                br#"{"inuit":{"appearance":"dark"}}"#
            } else {
                br#"{"inuit":{"appearance":"light"}}"#
            },
            viewport.0,
            viewport.1,
            env.scale,
        )
        .map_err(|error| error.to_string())
    }

    fn draw(&mut self) -> Result<Frame<'_>, String> {
        let frame = Self::layout(&mut self.host, &self.ir, self.viewport, self.cx.env)?;
        if self.centers.is_empty() {
            let scale = frame.screen.scale;
            for (node, layout) in frame.screen.nodes.iter().zip(frame.layout.nodes.iter()) {
                let r = layout.rect;
                self.centers.push((
                    node.key.to_owned(),
                    ((r.x + r.w / 2.) / scale, (r.y + r.h / 2.) / scale),
                ));
            }
        }
        Ok(frame)
    }

    fn target(&mut self, x: f32, y: f32) -> Option<usize> {
        if self.ir.is_empty() {
            return None;
        }
        let frame = Self::layout(&mut self.host, &self.ir, self.viewport, self.cx.env)
            .expect("cannot lay out Rune view");
        let scale = frame.screen.scale;
        let hit = frame.hit(x * scale, y * scale);
        let press = hit.and_then(|hit| frame.screen.pressable(hit));
        if !self.order.targets.is_empty() {
            let mut target = None;
            let mut at = hit;
            let mut reached_press = false;
            while let Some(index) = at {
                let node = &frame.screen.nodes[index as usize];
                reached_press |= press == at;
                // A key and an absent press event cannot distinguish two siblings.
                target = self.order.targets.iter().enumerate().position(|(i, t)| {
                    if t.id != node.key {
                        return false;
                    }
                    let mut child = index;
                    for position in
                        std::iter::once(t.position).chain(self.order.parents(i).map(|s| s.position))
                    {
                        let parent = frame.screen.nodes[child as usize].parent;
                        if child != frame.screen.nodes[parent as usize].first_child + position {
                            return false;
                        }
                        child = parent;
                    }
                    child == inuit_core::tree::ROOT
                });
                if target.is_some() || index == inuit_core::tree::ROOT {
                    break;
                }
                at = Some(node.parent);
            }
            self.queued.push(Pending::Focus(target));
            // A focusable child blocks a press above it, but not one inside it.
            if target.is_some() && !reached_press {
                return None;
            }
        }
        frame.screen.node(press?)?.event.parse().ok()
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.down = self.target(x, y).map(|index| (index, x, y));
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        let Some((index, px, py)) = self.down.take() else {
            return;
        };
        // A stationary release belongs to the captured button, even after a key event.
        if (x, y) != (px, py) {
            if !Rect::new(0., 0., self.viewport.0, self.viewport.1).contains(x, y) {
                return;
            }
            // Track the captured button's bounds, even over another control inside it.
            let frame = Self::layout(&mut self.host, &self.ir, self.viewport, self.cx.env)
                .expect("cannot lay out Rune view");
            let scale = frame.screen.scale;
            let mut nodes = frame.screen.nodes.iter().zip(frame.layout.nodes);
            if !nodes.any(|(node, laid)| {
                laid.contains(x * scale, y * scale) && node.event.parse() == Ok(index)
            }) {
                return;
            }
        }
        self.queued.push(Pending::Press(index));
    }

    pub fn key(&mut self, event: KeyEvent) {
        self.queued.push(Pending::Key(event, Tx::default()));
    }

    pub fn repeat_key(&mut self, event: KeyEvent) {
        self.queued.push(Pending::Key(
            event,
            Tx {
                key_repeat: true,
                ..Tx::default()
            },
        ));
    }

    pub fn frame(&mut self, _dt: f64) -> bool {
        if !self.update() {
            return false;
        }
        self.draw().expect("cannot lay out Rune view");
        true
    }

    fn unique_handler(&self, key: &str) -> Option<usize> {
        let mut hits = self
            .handlers
            .iter()
            .enumerate()
            .filter(|(_, (id, _))| id.as_deref() == Some(key));
        let (index, _) = hits.next()?;
        hits.next().is_none().then_some(index)
    }

    fn update(&mut self) -> bool {
        // Pointer events refer to indices in the hit-tested view. Finish those
        // before rebuilding, then let each queued key see the preceding edit.
        let mut queue = std::mem::take(&mut self.queued);
        let prefix = queue
            .iter()
            .rposition(|e| !matches!(e, Pending::Key(..)))
            .map_or(1, |i| i + 1);
        let mut events = queue.drain(..);
        let mut changed = self.dispatch(events.by_ref().take(prefix));
        while !events.as_slice().is_empty() {
            changed |= self.dispatch(events.by_ref().take(1));
        }
        drop(events);
        self.queued = queue;
        changed
    }

    fn dispatch(&mut self, events: impl Iterator<Item = Pending>) -> bool {
        let mut dirty = std::mem::take(&mut self.dirty);
        let runs = &self.order.runs;
        let run_at = |i| self.order.run_at(i);
        let tab_target = |from: Option<usize>, back: bool| {
            let n = self.order.targets.len();
            let current = from.and_then(run_at);
            let advance = |start: usize, end: usize| {
                if back {
                    if start == 0 { n - 1 } else { start - 1 }
                } else if end == n {
                    0
                } else {
                    end
                }
            };
            let mut i = match (from, current) {
                (_, Some(run)) => advance(run.start, run.end),
                (Some(i), None) => advance(i, i + 1),
                (None, None) => advance(0, 0),
            };
            while let Some(run) = run_at(i) {
                // Only the focused run represents its group. All other groups
                // enter at their first run, even when moving backwards.
                if let Some(active) = current
                    && active.start == run.start
                {
                    return from;
                }
                if runs[run.first].start == run.start
                    && current.is_none_or(|r| r.first != run.first)
                {
                    return Some(run.start);
                }
                i = advance(run.start, run.end);
            }
            Some(i)
        };
        'events: for event in events {
            match event {
                Pending::Focus(target) => self.focused = target,
                Pending::Press(index) => {
                    self.handlers[index].1(&mut self.state);
                    self.down = None;
                    dirty = true;
                }
                Pending::Key(event, mut tx) => {
                    if tx.key_repeat() {
                        if let Some(held) = &self.activation
                            && held.key == event.key
                            && !held.matches_focus(&self.order, self.focused)
                        {
                            continue;
                        }
                    } else {
                        self.activation = (matches!(event.key, Key::Enter | Key::Escape)
                            || matches!(&event.key, Key::Text(t) if t == " "))
                        .then(|| {
                            Box::new(HeldActivation {
                                key: event.key.clone(),
                                target: self.focused.map(|i| {
                                    let t = &self.order.targets[i];
                                    (t.id.clone(), t.positional.then_some(t.position))
                                }),
                                parents: self
                                    .focused
                                    .into_iter()
                                    .flat_map(|i| self.order.parents(i))
                                    .map(|s| s.id.clone())
                                    .collect(),
                            })
                        });
                    }
                    let tab = event.key == Key::Tab
                        && matches!(event.mods, Mods::NONE | Mods::SHIFT)
                        && !self.order.targets.is_empty();
                    if let Some(i) = self.focused {
                        let target = self.order.targets[i].handler;
                        let route = std::iter::successors(Some(target), |&j| self.keys[j].parent);
                        self.preview_path.clear();
                        if self.order.has_preview {
                            self.preview_path.extend(route.clone());
                        }
                        let previews = self
                            .preview_path
                            .iter()
                            .rev()
                            .map(|&j| (j, &self.keys[j].preview));
                        let bubbles = route.map(|j| (j, &self.keys[j].handle));
                        for (index, handler) in previews.chain(bubbles) {
                            tx.key_on_focused = index == target;
                            if let Some(handle) = handler
                                && handle(&mut self.state, &event, &mut tx)
                            {
                                dirty = true;
                                continue 'events;
                            }
                        }
                        tx.key_on_focused = false;
                        if event.mods == Mods::NONE
                            && matches!(&event.key, Key::Text(t) if t == " ")
                        {
                            if !tx.key_repeat()
                                && let Some(press) = self.keys[target].press
                            {
                                self.handlers[press].1(&mut self.state);
                                dirty = true;
                            }
                            continue;
                        }
                        if tab {
                            self.focused = tab_target(Some(i), event.mods.shift);
                            continue;
                        }
                        if event.mods == Mods::NONE
                            && let Some(run) = run_at(i)
                        {
                            let first = &runs[run.first];
                            let dest = match event.key {
                                Key::Left | Key::Up => Some(if i == run.start {
                                    runs[run.prev].end - 1
                                } else {
                                    i - 1
                                }),
                                Key::Right | Key::Down => Some(if i + 1 == run.end {
                                    runs[run.next].start
                                } else {
                                    i + 1
                                }),
                                Key::Home => Some(first.start),
                                Key::End => Some(runs[first.prev].end - 1),
                                _ => None,
                            };
                            if dest.is_some() {
                                self.focused = dest;
                                continue;
                            }
                        }
                    }
                    if self
                        .on_key
                        .is_some_and(|handle| handle(&mut self.state, &event, &mut tx))
                    {
                        dirty = true;
                    } else if tab {
                        self.focused = tab_target(None, event.mods.shift);
                    }
                }
            }
        }
        if !dirty {
            return false;
        }
        // A key or appearance change can rebuild a held button. Carry its key, never its index.
        let held = self.down.take().and_then(|(index, x, y)| {
            let key = self.handlers[index].0.as_deref()?;
            self.unique_handler(key)?;
            Some((self.handlers[index].0.take()?, x, y))
        });
        self.centers.clear();
        self.handlers.clear();
        let previous = std::mem::take(&mut self.order);
        self.keys.clear();
        let mut view = (self.view)(&self.state, &mut self.cx);
        view.resolve_focus_keys(&mut Default::default());
        let root = view.lower(
            &mut self.handlers,
            &mut self.order,
            &mut self.keys,
            None,
            None,
            0,
        );
        self.focused = self.focused.and_then(|i| self.order.restore(&previous, i));
        if let Some((key, x, y)) = held
            && let Some(index) = self.unique_handler(&key)
        {
            self.down = Some((index, x, y));
        }
        self.ir = json!({"version":7, "root":[root]}).to_string().into_bytes();
        true
    }

    pub fn click(&mut self, key: &str) {
        self.frame(0.0);
        let (x, y) = self
            .find(key)
            .unwrap_or_else(|| panic!("no Rune element named {key}"));
        self.pointer_down(x, y);
        self.pointer_up(x, y);
        self.frame(0.0);
    }
}

#[cfg(target_os = "linux")]
impl<S: 'static> inuit_window::LinuxFrames for Runtime<S> {
    fn linux_press(&mut self, _: usize, _: u32, _: u32, _: bool, _: bool, _: bool) {}

    fn linux_command(&mut self, index: usize, symbol: Option<char>) -> bool {
        if let Some(c) = symbol {
            self.commands.push((index, c));
        }
        symbol.is_none()
    }
}

impl<S: 'static> inuit_window::Frames for Runtime<S> {
    fn frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        self.frame_with_repeats(width, height, scale, input, &[], draw)
    }

    fn frame_with_repeats(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        repeats: &[usize],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        if self.viewport != (width, height) || self.cx.env.scale != scale {
            self.viewport = (width, height);
            self.cx.env.scale = scale;
            self.down = None;
            self.dirty = true;
        }
        self.update();
        for (index, event) in input.iter().enumerate() {
            let tx = || Tx {
                key_repeat: repeats.binary_search(&index).is_ok(),
                ..Tx::default()
            };
            let mut key = |key, shift| {
                let mods = if shift { Mods::SHIFT } else { Mods::NONE };
                self.queued.push(Pending::Key(KeyEvent { key, mods }, tx()));
            };
            match *event {
                Input::Text(ref text)
                    if (self.on_key.is_some() || self.focused.is_some()) && !text.is_empty() =>
                {
                    key(Key::Text(text.clone()), self.shift)
                }
                #[cfg(target_os = "linux")]
                Input::Key(inuit::Key::Command(ref chord))
                    if self.on_key.is_some() || self.focused.is_some() =>
                {
                    let symbol = self
                        .commands
                        .binary_search_by_key(&index, |entry| entry.0)
                        .ok()
                        .map(|i| self.commands[i].1);
                    let Some(event) = linux_shortcut(&chord.name, symbol) else {
                        continue;
                    };
                    self.queued.push(Pending::Key(event, tx()));
                }
                Input::Key(inuit::Key::Modifier {
                    modifier: "shift",
                    pressed,
                }) => {
                    self.shift = pressed;
                    continue;
                }
                Input::Key(inuit::Key::Move { to, extend }) => {
                    let direction = match to {
                        Move::Backward => Key::Left,
                        Move::Forward => Key::Right,
                        Move::Start => Key::Home,
                        Move::End => Key::End,
                    };
                    key(direction, extend)
                }
                Input::Key(inuit::Key::Tab) => key(Key::Tab, false),
                Input::Key(inuit::Key::BackTab) => key(Key::Tab, true),
                Input::Key(inuit::Key::Up) => key(Key::Up, self.shift),
                Input::Key(inuit::Key::Down) => key(Key::Down, self.shift),
                Input::Key(inuit::Key::Enter) => key(Key::Enter, self.shift),
                Input::Key(inuit::Key::Backspace) => key(Key::Backspace, self.shift),
                Input::Key(inuit::Key::Delete) => key(Key::Delete, self.shift),
                Input::Key(inuit::Key::Escape) => key(Key::Escape, self.shift),
                Input::PressDown(x, y) => self.pointer_down(x / scale, y / scale),
                Input::PressUp(x, y) => self.pointer_up(x / scale, y / scale),
                Input::Tap(x, y) => {
                    self.pointer_down(x / scale, y / scale);
                    self.pointer_up(x / scale, y / scale);
                }
                _ => continue,
            }
            self.update();
        }
        #[cfg(target_os = "linux")]
        self.commands.clear();
        let frame = self.draw()?;
        draw(inuit_gpu::Source {
            records: frame.records,
            masks: &frame.pages,
            pictures: &frame.images,
            marks: &frame.marks,
        });
        Ok(())
    }
}

fn script_mods(step: &Value) -> Mods {
    let mut mods = Mods::NONE;
    for (option, value) in step.as_object().unwrap() {
        let flag = match option.as_str() {
            "t" | "type" | "name" | "repeat" => continue,
            "cmd" => &mut mods.cmd,
            "ctrl" => &mut mods.ctrl,
            "alt" => &mut mods.alt,
            "logo" => &mut mods.logo,
            "shift" => &mut mods.shift,
            _ => panic!("unsupported key option: {option}"),
        };
        *flag = value.as_bool().expect("expected boolean modifier");
    }
    // Script ctrl is physical only. Only cmd implies a second flag.
    if mods.cmd {
        if cfg!(any(target_os = "macos", target_os = "ios")) {
            mods.logo = true;
        } else {
            mods.ctrl = true;
        }
    }
    mods
}

pub fn run<S: 'static>(spec: AppSpec<S>) {
    let mut args = std::env::args().skip(1);
    let mut scale = 2.0;
    let mut theme = None;
    let (mut snap, mut tree, mut script) = (None, None, None);
    let mut state = (spec.init)();
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .unwrap_or_else(|| panic!("missing value for {flag}"));
        match flag.as_str() {
            "--snap" => snap = Some(value),
            "--tree" => tree = Some(value),
            "--script" => script = Some(value),
            "--scale" => scale = value.parse().expect("invalid scale"),
            "--theme" => theme = Some(value),
            "--scene" => {
                let (_, set) = spec
                    .scenes
                    .iter()
                    .find(|(name, _)| *name == value)
                    .unwrap_or_else(|| panic!("unknown scene {value}"));
                set(&mut state);
            }
            _ => panic!("unsupported Rune option: {flag}"),
        }
    }
    let headless = snap.is_some() || tree.is_some() || script.is_some();
    let dark = match theme.as_deref() {
        Some("light") => false,
        Some("dark") => true,
        _ => headless,
    };
    let mut rt = Runtime::new(state, spec.view, spec.size, Env::new(dark, scale));
    rt.on_key = spec.on_key;
    if !headless {
        let options = inuit_window::Options {
            size: spec.size,
            title: spec.title.into_owned(),
        };
        #[cfg(not(target_os = "linux"))]
        use inuit_window::show;
        #[cfg(target_os = "linux")]
        use inuit_window::show_with_origin as show;
        return show(options, Box::new(rt)).expect("cannot open Rune window");
    }
    rt.frame(0.0);
    if let Some(path) = script {
        let steps: Vec<Value> =
            serde_json::from_slice(&fs::read(path).expect("cannot read script"))
                .expect("expected a Rune script array");
        for step in steps {
            match step["type"].as_str() {
                Some("tap" | "click") => rt.click(step["key"].as_str().expect("expected a key")),
                Some("key") => {
                    let mods = script_mods(&step);
                    let key = match step["name"].as_str().expect("expected a key name") {
                        "Enter" => Key::Enter,
                        "Backspace" => Key::Backspace,
                        "Delete" => Key::Delete,
                        "Escape" => Key::Escape,
                        "Left" => Key::Left,
                        "Right" => Key::Right,
                        "Up" => Key::Up,
                        "Down" => Key::Down,
                        "Home" => Key::Home,
                        "End" => Key::End,
                        "Tab" => Key::Tab,
                        name if mods.cmd && name.len() == 1 => {
                            Key::Command(name.as_bytes()[0].to_ascii_lowercase() as char)
                        }
                        name if name.chars().count() == 1 => Key::Text(name.into()),
                        name => panic!("unsupported Rune key: {name}"),
                    };
                    let event = KeyEvent { key, mods };
                    if step["repeat"].as_bool().unwrap_or(false) {
                        rt.repeat_key(event);
                    } else {
                        rt.key(event);
                    }
                    rt.frame(0.);
                }
                _ => panic!("only keyed taps, clicks and key events are supported"),
            }
        }
    }
    let frame = rt.draw().expect("cannot draw Rune view");
    if let Some(path) = snap {
        inuit::write_png(
            &path,
            frame.layout.width as u32,
            frame.layout.height as u32,
            &inuit::software(&frame),
        )
        .expect("cannot write snapshot");
    }
    if let Some(path) = tree {
        fs::write(path, inuit::tree_json(&frame).to_string()).expect("cannot write tree");
    }
}

#[test]
fn ambiguous_press_keys_stay_clickable_without_stealing_keyboard_focus() {
    let mut rt = Runtime::new(
        String::new(),
        |_, _| {
            let button = |label| {
                crate::el()
                    .size(100., 30.)
                    .focusable(true)
                    .on_press(move |s: &mut String| s.push(label))
            };
            crate::col()
                .size(100., 240.)
                .child(button('a'))
                .child(button('b').key(""))
                .child(button('c').key("dup"))
                .child(button('d').key("dup"))
                .child(button('e').key("tracked"))
                .child(
                    button('f')
                        .key("tracked")
                        .on_key(|_: &mut String, _, _| false),
                )
                .child(button('g').key("tracked"))
                .child(button('h').key("unique"))
        },
        (100., 240.),
        Env::default(),
    );
    rt.frame(0.);
    for i in 0..8 {
        let y = 15. + 30. * i as f32;
        rt.pointer_down(10., y);
        rt.pointer_up(10., y);
        rt.frame(0.);
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
    }
    assert_eq!(rt.state, "abcdeffghh");
    for _ in 0..2 {
        rt.key(Key::Tab.into());
        rt.frame(0.);
        rt.key(Key::Text(" ".into()).into());
        rt.frame(0.);
    }
    assert_eq!(rt.state, "abcdeffghhfh");
}

#[test]
fn appearance_rebuilds_the_view_and_inuit_context_without_losing_a_press() {
    let mut rt = Runtime::new(
        0,
        |_, cx| {
            let mode = if cx.system_dark() { "dark" } else { "light" };
            let mut button = crate::el()
                .key("add")
                .size(80., 40.)
                .fill(crate::Color::srgb_u8(240, 224, 192))
                .on_press(|n: &mut i32| *n += 1)
                .child(crate::el().key(mode).size(4., 4.));
            // Only Inuit selects this fill, independently of the view's key.
            button.node["adaptive"] = json!([{"tier":0, "dark":true, "style":{
                "width":80, "height":40, "backgroundColor":"#112233"
            }}]);
            button
        },
        (80., 40.),
        Env::new(false, 2.),
    );
    rt.click("add");
    assert_eq!(rt.state, 1);
    assert!(rt.find("light").is_some());
    rt.pointer_down(40., 20.);
    rt.set_system_dark(true);
    assert!(rt.env().system_dark);
    assert_eq!(rt.env().scale, 2.);
    assert!(rt.frame(0.));
    assert!(rt.find("dark").is_some());
    let center = (40 * 160 + 80) * 4; // Device pixels, BGR plus an unused byte.
    assert_eq!(
        &inuit::software(&rt.draw().unwrap())[center..center + 3],
        &[51, 34, 17]
    );
    rt.set_system_dark(true);
    assert!(!rt.frame(0.));
    rt.pointer_up(40., 20.);
    rt.frame(0.);
    assert_eq!(rt.state, 2);
    rt.set_system_dark(false);
    assert!(rt.frame(0.));
    assert!(rt.find("light").is_some());
    assert_eq!(
        &inuit::software(&rt.draw().unwrap())[center..center + 3],
        &[192, 224, 240]
    );
    assert_eq!(rt.state, 2);
}

#[test]
fn repeat_belongs_to_one_queued_key() {
    let mut rt = Runtime::new(Vec::new(), |_, _| crate::el(), (80., 40.), Env::default());
    rt.on_key = Some(|events, event, tx| {
        events.push((event.clone(), tx.key_repeat()));
        !tx.key_repeat()
    });
    rt.frame(0.);
    let down = KeyEvent {
        key: Key::Down,
        mods: Mods::ALT,
    };
    rt.key(down.clone());
    rt.repeat_key(down.clone());
    rt.key(down.clone());
    assert!(rt.state.is_empty());
    assert!(rt.frame(0.));
    rt.repeat_key(Key::Enter.into());
    assert!(!rt.frame(0.));
    assert_eq!(
        rt.state,
        [
            (down.clone(), false),
            (down.clone(), true),
            (down, false),
            (Key::Enter.into(), true),
        ]
    );
}

#[test]
fn native_repeat_positions_include_ignored_inputs_and_reset_each_frame() {
    use inuit_window::Frames;
    let mut rt = Runtime::new(Vec::new(), |_, _| crate::el(), (80., 40.), Env::default());
    rt.on_key = Some(|events, _, tx| {
        events.push(tx.key_repeat());
        false
    });
    let down = Input::Key(inuit::Key::Down);
    let batch = [
        down.clone(),
        Input::Hover(None),
        down.clone(),
        down,
        Input::Text("q".into()),
    ];
    rt.frame_with_repeats(80., 40., 1., &batch, &[2, 4], &mut |_| {})
        .unwrap();
    Frames::frame(&mut rt, 80., 40., 1., &batch, &mut |_| {}).unwrap();
    assert_eq!(
        rt.state,
        [false, true, false, true, false, false, false, false]
    );
}

#[test]
fn window_keys_and_presses_keep_input_order() {
    use inuit_window::Frames;
    let mut rt = Runtime::new(
        String::new(),
        |_, _| {
            crate::el()
                .size(80., 40.)
                .on_press(|s: &mut String| s.push('!'))
        },
        (80., 40.),
        Env::new(false, 1.),
    );
    rt.on_key = Some(|s, event, _| {
        match &event.key {
            Key::Text(t) => s.push_str(t),
            Key::Enter => s.push('+'),
            Key::Escape => s.push('-'),
            _ => panic!("unexpected key"),
        }
        true
    });
    Frames::frame(
        &mut rt,
        80.,
        40.,
        1.,
        &[
            Input::Text("2".into()),
            Input::Tap(20., 20.),
            Input::Key(inuit::Key::Enter),
            Input::Pasted("ignored".into()),
            Input::Key(inuit::Key::Escape),
        ],
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(rt.state, "2!+-");
}

#[test]
#[cfg(target_os = "linux")]
fn linux_shortcuts_distinguish_primary_from_super_and_script_control() {
    use inuit_window::{Chord, Frames};
    let mut rt = Runtime::new(Vec::new(), |_, _| crate::el(), (80., 40.), Env::default());
    rt.on_key = Some(|events, event, _| {
        events.push(event.clone());
        false
    });
    let chord = |name| Input::Key(inuit::Key::Command(Chord::named(name)));
    Frames::frame(
        &mut rt,
        80.,
        40.,
        1.,
        &[
            chord("ctrl+a"),
            Input::Key(inuit::Key::SelectAll),
            chord("cmd+b"),
            chord("ctrl+alt+shift+right"),
            chord("ctrl+shift+1"),
            chord("ctrl+space"),
            chord("ctrl+f12"),
            Input::Text("x".into()),
            chord("ctrl+backspace"),
            chord("alt+delete"),
        ],
        &mut |_| {},
    )
    .unwrap();
    let primary = Mods {
        ctrl: true,
        ..Mods::CMD
    };
    assert_eq!(script_mods(&json!({"ctrl":true})), Mods::CTRL);
    assert_eq!(script_mods(&json!({"cmd":true})), primary);
    assert_eq!(rt.state.len(), 8);
    assert!(rt.state[0].is_command('A'));
    assert_eq!(rt.state[0].mods, primary);
    assert_eq!(
        rt.state[1],
        KeyEvent {
            key: Key::Text("b".into()),
            mods: Mods::LOGO
        }
    );
    assert_eq!(
        rt.state[2],
        KeyEvent {
            key: Key::Right,
            mods: Mods {
                alt: true,
                shift: true,
                ..primary
            }
        }
    );
    assert_eq!(rt.state[3].key, Key::Command('!'));
    assert_eq!(rt.state[4].key, Key::Text(" ".into()));
    assert!(rt.state[4].is_command(' '));
    assert_eq!(rt.state[5], Key::Text("x".into()).into());
    assert_eq!(
        rt.state[6],
        KeyEvent {
            key: Key::Backspace,
            mods: primary
        }
    );
    assert_eq!(
        rt.state[7],
        KeyEvent {
            key: Key::Delete,
            mods: Mods::ALT
        }
    );
}

#[test]
#[cfg(target_os = "linux")]
fn control_uses_layout_symbols_only_for_the_matching_press() {
    use inuit_window::{Chord, Frames, LinuxFrames};
    let mut rt = Runtime::new(Vec::new(), |_, _| crate::el(), (80., 40.), Env::default());
    rt.on_key = Some(|keys, event, tx| {
        keys.push((event.key.clone(), tx.key_repeat()));
        false
    });
    let chord = |name| Input::Key(inuit::Key::Command(Chord::named(name)));
    assert!(rt.linux_command(0, None));
    rt.linux_command(0, Some('A'));
    rt.linux_command(2, Some('/'));
    rt.linux_command(3, Some('Ö'));
    let batch = [
        chord("ctrl+q"),
        Input::Text("a".into()),
        chord("ctrl+shift+7"),
        chord("ctrl+shift+;"),
    ];
    Frames::frame(&mut rt, 80., 40., 1., &batch, &mut |_| {}).unwrap();
    rt.linux_command(0, Some('a'));
    rt.frame_with_repeats(80., 40., 1., &batch[..1], &[0], &mut |_| {})
        .unwrap();
    Frames::frame(&mut rt, 80., 40., 1., &batch[..1], &mut |_| {}).unwrap();
    assert_eq!(
        rt.state,
        [
            (Key::Command('a'), false),
            (Key::Text("a".into()), false),
            (Key::Command('/'), false),
            (Key::Command(';'), false),
            (Key::Command('a'), true),
            (Key::Command('q'), false),
        ]
    );
}

#[test]
fn navigation_preserves_shift_across_window_frames() {
    use inuit::Key as K;
    use inuit_window::Frames;
    let mut rt = Runtime::new(
        Vec::new(),
        |_, _| crate::el(),
        (80., 40.),
        Env::new(false, 1.),
    );
    rt.on_key = Some(|events, e, _| {
        events.push((e.key.clone(), e.mods));
        false
    });
    let shift = |pressed| {
        Input::Key(K::Modifier {
            modifier: "shift",
            pressed,
        })
    };
    Frames::frame(&mut rt, 80., 40., 1., &[shift(true)], &mut |_| {}).unwrap();
    Frames::frame(
        &mut rt,
        80.,
        40.,
        1.,
        &[
            Input::Key(K::Up),
            Input::Key(K::Backspace),
            Input::Key(K::Delete),
            shift(false),
            Input::Key(K::Delete),
            Input::Key(K::Backspace),
            Input::Key(K::Down),
            Input::Key(K::BackTab),
            Input::Key(K::Tab),
            Input::Key(K::Move {
                to: Move::Start,
                extend: true,
            }),
            Input::Key(K::Move {
                to: Move::Forward,
                extend: false,
            }),
        ],
        &mut |_| {},
    )
    .unwrap();
    assert_eq!(
        rt.state,
        [
            (Key::Up, Mods::SHIFT),
            (Key::Backspace, Mods::SHIFT),
            (Key::Delete, Mods::SHIFT),
            (Key::Delete, Mods::NONE),
            (Key::Backspace, Mods::NONE),
            (Key::Down, Mods::NONE),
            (Key::Tab, Mods::SHIFT),
            (Key::Tab, Mods::NONE),
            (Key::Home, Mods::SHIFT),
            (Key::Right, Mods::NONE),
        ]
    );
}

#[test]
fn centered_auto_text_keeps_its_measured_width_on_overflow() {
    use crate::{el, row, text};
    let centers = |width| {
        let mut rt = Runtime::new(
            (),
            |_, _| {
                row()
                    .w_full()
                    .h_full()
                    .center()
                    .child(el().key("box").size(240., 60.))
                    .child(text("Changed today").key("label"))
            },
            (width, 120.),
            Env::new(false, 2.),
        );
        rt.frame(0.);
        (rt.find("box").unwrap(), rt.find("label").unwrap())
    };
    let (wide, _) = centers(400.);
    let (narrow, label) = centers(240.);
    assert!((wide.0 - narrow.0 - 80.).abs() < 0.01);
    assert_eq!(label, (240., 60.));
}

#[test]
fn adding_press_handlers_preserves_unstyled_and_square_boxes() {
    use crate::{Color, el, row};
    let mut rt = Runtime::new(
        false,
        |active, _| {
            let mut plain = el().key("plain").size(40., 32.);
            let mut square = el().size(40., 32.).fill(Color::srgb_u8(18, 34, 56));
            if *active {
                plain = plain.on_press(|active: &mut bool| *active = false);
                square = square.on_press(|active: &mut bool| *active = false);
            }
            row()
                .w_full()
                .h_full()
                .fill(Color::srgb_u8(240, 217, 190))
                .child(plain)
                .child(square)
                .child(
                    el().key("enable")
                        .size(40., 32.)
                        .on_press(|active: &mut bool| *active = true),
                )
        },
        (120., 32.),
        Env::new(false, 1.),
    );
    rt.frame(0.);
    let before = inuit::software(&rt.draw().unwrap());
    rt.click("enable");
    assert!(rt.state);
    let after = inuit::software(&rt.draw().unwrap());
    assert!(before == after, "on_press changed the box pixels");
    rt.click("plain");
    assert!(!rt.state);
}

#[test]
fn a_press_belongs_to_the_layout_that_received_it() {
    use crate::{el, row};
    use inuit::Input::{Drag, PressDown, PressUp, Tap};
    use inuit_window::Frames;

    let mut rt = Runtime::new(
        0,
        |_, _| {
            row().w_full().center().child(
                el().key("wide")
                    .size(160., 40.)
                    .on_press(|n: &mut i32| *n += 1),
            )
        },
        (100., 40.),
        Env::new(false, 1.),
    );
    let send = |rt: &mut Runtime<i32>, width, scale, events: &[Input]| {
        Frames::frame(rt, width, 40., scale, events, &mut |_| {}).unwrap();
    };
    // The box extends past the viewport. Its clipped portion must not be clickable.
    send(&mut rt, 100., 1., &[PressDown(50., 20.), PressUp(110., 20.)]);
    send(&mut rt, 100., 1., &[Tap(110., 20.), PressDown(50., 20.)]);
    assert_eq!(rt.state, 0);
    send(&mut rt, 200., 1., &[PressUp(50., 20.), PressDown(60., 20.)]);
    assert_eq!(rt.find("wide"), Some((100., 20.)));
    send(&mut rt, 200., 2., &[PressUp(120., 40.)]);
    assert_eq!(rt.state, 0);
    send(
        &mut rt,
        200.,
        2.,
        &[
            PressDown(120., 40.),
            Drag(390., 40.),
            Drag(120., 40.),
            PressUp(120., 40.),
            PressDown(120., 40.),
            PressUp(390., 40.),
            Tap(300., 40.),
        ],
    );
    assert_eq!(rt.state, 2);
}
