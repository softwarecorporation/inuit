//! A source-compatible subset of Anomaly Rune, drawn by Inuit.
#![forbid(unsafe_code)]

use serde_json::{Value, json};
use std::{any::Any, borrow::Cow, marker::PhantomData};

mod runtime;
pub use runtime::{Runtime, run};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Color([u8; 4]);

impl Color {
    pub fn srgb_u8(r: u8, g: u8, b: u8) -> Self {
        Self::srgba_u8(r, g, b, 255)
    }

    pub fn srgba_u8(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self([r, g, b, a])
    }

    pub fn hex(self) -> String {
        format!("#{:08x}", u32::from_be_bytes(self.0))
    }
}

pub fn hex(s: &str) -> Option<Color> {
    let s = s.strip_prefix('#')?;
    if !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let n = u32::from_str_radix(s, 16).ok()?;
    Some(match s.len() {
        3 => Color::srgb_u8(
            (n >> 8) as u8 * 17,
            ((n >> 4) & 15) as u8 * 17,
            (n & 15) as u8 * 17,
        ),
        6 => Color(((n << 8) | 255).to_be_bytes()),
        8 => Color(n.to_be_bytes()),
        _ => return None,
    })
}

type Press = Box<dyn Fn(&mut dyn Any)>;
type FocusKey = Box<dyn Fn(&mut dyn Any, &KeyEvent, &mut Tx) -> bool>;

fn focus_key<S: 'static>(f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static) -> FocusKey {
    Box::new(move |s, event, tx| {
        f(
            s.downcast_mut().expect("wrong Rune key state type"),
            event,
            tx,
        )
    })
}

struct KeyHandler {
    preview: Option<FocusKey>,
    handle: Option<FocusKey>,
    press: Option<usize>,
    parent: Option<usize>,
}

// Runs are in target order. A nested group splits its parent into separate
// runs, linked in a cycle so an arrow can skip the entire nested subtree.
struct FocusRun {
    start: usize,
    end: usize,
    first: usize,
    prev: usize,
    next: usize,
}

#[derive(Clone, PartialEq)]
enum ParentId {
    Key(String),
    Position(usize),
}

struct FocusScope {
    children: std::ops::Range<usize>,
    id: ParentId,
    position: u32,
    focusable: bool,
    group: bool,
}

struct FocusTarget {
    id: String,
    handler: usize,
    position: u32,
    positional: bool,
}

#[derive(Default)]
struct FocusOrder {
    targets: Vec<FocusTarget>,
    runs: Vec<FocusRun>,
    scopes: Vec<FocusScope>,
    has_preview: bool,
}

impl FocusOrder {
    fn run_at(&self, i: usize) -> Option<&FocusRun> {
        self.runs
            .get(self.runs.partition_point(|r| r.end <= i))
            .filter(|r| r.start <= i)
    }

    fn parents(&self, i: usize) -> impl Iterator<Item = &FocusScope> {
        self.scopes
            .iter()
            .filter(move |scope| scope.children.contains(&i))
    }

    fn restore(&self, old: &Self, i: usize) -> Option<usize> {
        if self.targets.is_empty() {
            return None;
        }
        let find = |j: usize, mut range: std::ops::Range<usize>| {
            let previous = &old.targets[j];
            range.find(|&k| {
                let target = &self.targets[k];
                target.id == previous.id
                    && target.positional == previous.positional
                    && (!target.positional || target.position == previous.position)
                    && self
                        .parents(k)
                        .map(|s| &s.id)
                        .eq(old.parents(j).map(|s| &s.id))
            })
        };
        let survivor = |j| find(j, 0..self.targets.len());
        if let Some(same) = survivor(i) {
            return Some(same);
        }
        // Search inside out, preferring the next child, then the previous
        // child, then the container itself.
        let search = |pick: &dyn Fn(usize) -> Option<usize>| {
            let mut start = i;
            let mut end = i + 1;
            for scope in old.parents(i) {
                let children = &scope.children;
                let scope_start = children.start - usize::from(scope.focusable);
                if let Some(next) = (end..children.end)
                    .chain((scope_start..start).rev())
                    .find_map(pick)
                {
                    return Some(next);
                }
                start = scope_start;
                end = children.end;
            }
            (end..old.targets.len())
                .chain((0..start).rev())
                .find_map(pick)
        };
        if let Some(home) = old.parents(i).find(|s| s.group)
            && let Some(peer) = search(&|j| {
                let k = survivor(j)?;
                self.run_at(k)?;
                let group = old.parents(j).find(|s| s.group)?;
                std::ptr::eq(home, group).then_some(k)
            })
        {
            return Some(peer);
        }
        // A lost independent Tab stop prefers another one. Search the gaps
        // between runs so we don't rescan a whole group for each old member.
        if old.run_at(i).is_none()
            && !self.runs.is_empty()
            && let Some(stop) = search(&|j| {
                let mut start = 0;
                for run in &self.runs {
                    if let Some(k) = find(j, start..run.start) {
                        return Some(k);
                    }
                    start = run.end;
                }
                find(j, start..self.targets.len())
            })
        {
            return Some(stop);
        }
        search(&survivor)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TextStyle {
    pub size: f32,
    pub weight: f32,
}

impl TextStyle {
    pub const fn new(size: f32, weight: f32) -> Self {
        Self { size, weight }
    }
}

pub mod tok {
    pub use super::TextStyle;

    pub mod type_ {
        use super::TextStyle;
        pub const BODY: TextStyle = TextStyle::new(13.0, 400.0);
        pub const LABEL: TextStyle = TextStyle::new(12.0, 500.0);
        pub const SECTION: TextStyle = TextStyle::new(11.5, 600.0);
        pub const TITLE: TextStyle = TextStyle::new(13.0, 600.0);
    }
}

pub struct El {
    node: Value,
    children: Vec<El>,
    press: Option<Press>,
    focusable: bool,
    unique_focus_key: bool,
    focus_group: bool,
    on_key_preview: Option<FocusKey>,
    on_key: Option<FocusKey>,
}

pub fn row() -> El {
    El {
        node: json!({"kind":"stack", "axis":"row", "style":{}}),
        children: vec![],
        press: None,
        focusable: false,
        unique_focus_key: true,
        focus_group: false,
        on_key_preview: None,
        on_key: None,
    }
}

pub fn el() -> El {
    row()
}

pub fn col() -> El {
    let mut element = row();
    element.node["axis"] = json!("column");
    element
}

pub fn text(content: impl Into<String>) -> El {
    El {
        node: json!({"kind":"text", "content":content.into(), "style":{}}),
        children: vec![],
        press: None,
        focusable: false,
        unique_focus_key: true,
        focus_group: false,
        on_key_preview: None,
        on_key: None,
    }
    .font(tok::type_::BODY)
}

impl El {
    pub fn font(mut self, style: TextStyle) -> Self {
        self.node["style"]["fontSize"] = json!(style.size);
        self.node["style"]["fontWeight"] = json!(style.weight.round() as u16);
        self.node["style"]["lineHeight"] = json!(1.25);
        self
    }

    pub fn child(mut self, child: El) -> Self {
        self.children.push(child);
        self
    }

    pub fn children(mut self, children: impl IntoIterator<Item = El>) -> Self {
        self.children.extend(children);
        self
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.node["style"]["id"] = json!(key.into());
        self
    }

    pub fn center(mut self) -> Self {
        self.node["alignItems"] = json!("center");
        self.node["justifyContent"] = json!("center");
        if self.node["axis"] == "row" {
            self.node["style"]["classes"] = json!(["inuit-center-overflow"]);
        }
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        self.node["spacing"] = json!(gap);
        self
    }

    pub fn padding(mut self, padding: f32) -> Self {
        self.node["style"]["padding"] = json!(padding);
        self
    }

    pub fn w(mut self, width: f32) -> Self {
        self.node["style"]["width"] = json!(width);
        self
    }

    pub fn h(mut self, height: f32) -> Self {
        self.node["style"]["height"] = json!(height);
        self
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.w(width).h(height)
    }
    pub fn w_full(self) -> Self {
        self.w(-1.0)
    }
    pub fn h_full(self) -> Self {
        self.h(-1.0)
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.node["style"]["cornerRadius"] = json!(radius);
        self
    }

    pub fn fill(mut self, color: Color) -> Self {
        self.node["style"]["backgroundColor"] = json!(color.hex());
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.node["style"]["foregroundColor"] = json!(color.hex());
        self
    }

    pub fn on_press<S: 'static>(mut self, f: impl Fn(&mut S) + 'static) -> Self {
        self.press = Some(Box::new(move |s| {
            f(s.downcast_mut().expect("wrong Rune press state type"))
        }));
        self
    }

    pub fn focusable(mut self, enabled: bool) -> Self {
        self.focusable = enabled;
        self
    }

    pub fn focus_group(mut self) -> Self {
        self.focus_group = true;
        self
    }

    /// Preview keys from the outermost ancestor down to the focused target.
    /// Returning true stops dispatch. This does not make the element focusable.
    pub fn on_key_preview<S: 'static>(
        mut self,
        f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.on_key_preview = Some(focus_key(f));
        self
    }

    pub fn on_key<S: 'static>(
        mut self,
        f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.on_key = Some(focus_key(f));
        self
    }

    // Resolve collisions before building group runs. An existing on_key target
    // wins regardless of tree order; ambiguous presses stay pointer-only.
    fn resolve_focus_keys<'a>(
        &'a mut self,
        seen: &mut std::collections::HashMap<&'a str, Option<&'a mut bool>>,
    ) {
        use std::collections::hash_map::Entry;
        if self.focusable {
            let id = self.node["style"]["id"].as_str();
            if self.on_key.is_some() {
                let key = id.expect("Rune focus targets require .key(...)");
                assert!(!key.is_empty(), "expected a unique Rune focus key: {key}");
                // None reserves the key for an on_key target.
                if let Some(previous) = seen.insert(key, None) {
                    let Some(flag) = previous else {
                        panic!("expected a unique Rune focus key: {key}");
                    };
                    *flag = false;
                }
            } else if let Some(key) = id.filter(|key| !key.is_empty()) {
                match seen.entry(key) {
                    Entry::Vacant(slot) => {
                        slot.insert(Some(&mut self.unique_focus_key));
                    }
                    Entry::Occupied(mut slot) => {
                        if let Some(flag) = slot.get_mut() {
                            **flag = false;
                        }
                        self.unique_focus_key = false;
                    }
                }
            } else {
                self.focusable = false;
            }
        }
        for child in &mut self.children {
            child.resolve_focus_keys(seen);
        }
    }

    fn lower(
        mut self,
        handlers: &mut Vec<(Option<String>, Press)>,
        order: &mut FocusOrder,
        keys: &mut Vec<KeyHandler>,
        mut group: Option<&mut Option<usize>>,
        mut parent: Option<usize>,
        position: usize,
    ) -> Value {
        let focusable = self.focusable && (self.unique_focus_key || self.press.is_none());
        if focusable || self.on_key.is_some() || self.on_key_preview.is_some() {
            order.has_preview |= self.on_key_preview.is_some();
            let index = keys.len();
            keys.push(KeyHandler {
                preview: self.on_key_preview,
                handle: self.on_key,
                press: self.press.as_ref().map(|_| handlers.len()),
                parent,
            });
            parent = Some(index);
            if focusable {
                let targets = &mut order.targets;
                let runs = &mut order.runs;
                let key = self.node["style"]["id"].as_str().unwrap();
                if let Some(head) = group.as_deref_mut() {
                    let start = targets.len();
                    let next = runs.len();
                    let first = *head.get_or_insert(next);
                    let prev = if first == next {
                        next
                    } else {
                        runs[first].prev
                    };
                    if prev < next && runs[prev].end == start {
                        runs[prev].end += 1;
                    } else {
                        runs.push(FocusRun {
                            start,
                            end: start + 1,
                            first,
                            prev,
                            next: first,
                        });
                        runs[prev].next = next;
                        runs[first].prev = next;
                    }
                }
                targets.push(FocusTarget {
                    id: key.to_owned(),
                    handler: index,
                    position: position as u32,
                    positional: !self.unique_focus_key,
                });
            }
        }
        if let Some(press) = self.press {
            if self.node["kind"] == "text" {
                self.node["label"] = self.node["content"].take();
            }
            self.node["kind"] = json!("button");
            // A Rune press handler adds no button chrome. Override Inuit's defaults only.
            let style = self.node["style"].as_object_mut().unwrap();
            style.entry("padding").or_insert(json!(0));
            style.entry("cornerRadius").or_insert(json!(0));
            style
                .entry("backgroundColor")
                .or_insert_with(|| json!("#00000000"));
            let key = style.get("id").and_then(Value::as_str).map(str::to_owned);
            self.node["onClick"] = json!(handlers.len().to_string());
            handlers.push((key, press));
        }
        if !self.children.is_empty() {
            let start = order.targets.len();
            let mut head = None;
            let mut active = if self.focus_group {
                Some(&mut head)
            } else if focusable {
                None
            } else {
                group
            };
            self.node["children"] = self
                .children
                .into_iter()
                .enumerate()
                .map(|(i, child)| {
                    child.lower(handlers, order, keys, active.as_deref_mut(), parent, i)
                })
                .collect();
            if start < order.targets.len() {
                let id = self.node["style"]["id"]
                    .as_str()
                    .map_or(ParentId::Position(position), |id| {
                        ParentId::Key(id.to_owned())
                    });
                order.scopes.push(FocusScope {
                    children: start..order.targets.len(),
                    id,
                    position: position as u32,
                    focusable,
                    group: self.focus_group,
                });
            }
        }
        self.node
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Env {
    pub system_dark: bool,
    pub scale: f32,
}

impl Env {
    pub const fn new(system_dark: bool, scale: f32) -> Self {
        Self { system_dark, scale }
    }
}

impl Default for Env {
    fn default() -> Self {
        Self::new(true, 1.)
    }
}

pub struct Cx<S> {
    env: Env,
    state: PhantomData<S>,
}

impl<S> Cx<S> {
    pub fn env(&self) -> Env {
        self.env
    }
    pub fn system_dark(&self) -> bool {
        self.env.system_dark
    }
}

type View<S> = fn(&S, &mut Cx<S>) -> El;
type Scene<S> = (&'static str, fn(&mut S));
type OnKey<S> = fn(&mut S, &KeyEvent, &mut Tx) -> bool;

#[non_exhaustive]
#[derive(Clone, Debug, PartialEq)]
pub enum Key {
    Text(String),
    Command(char),
    Enter,
    Backspace,
    Delete,
    Escape,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Tab,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mods {
    pub shift: bool,
    pub cmd: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub logo: bool,
}

impl Mods {
    pub const NONE: Self = Self {
        shift: false,
        cmd: false,
        alt: false,
        ctrl: false,
        logo: false,
    };
    pub const SHIFT: Self = Self {
        shift: true,
        ..Self::NONE
    };
    pub const CMD: Self = Self {
        cmd: true,
        ..Self::NONE
    };
    pub const CTRL: Self = Self {
        ctrl: true,
        ..Self::NONE
    };
    pub const ALT: Self = Self {
        alt: true,
        ..Self::NONE
    };
    pub const LOGO: Self = Self {
        logo: true,
        ..Self::NONE
    };

    pub fn primary(self) -> bool {
        self.cmd
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyEvent {
    pub key: Key,
    pub mods: Mods,
}

impl KeyEvent {
    pub fn is_command(&self, c: char) -> bool {
        match &self.key {
            Key::Command(k) => *k == c.to_ascii_lowercase(),
            Key::Text(t) => self.mods.cmd && c == ' ' && t == " ",
            _ => false,
        }
    }
}

impl From<Key> for KeyEvent {
    fn from(key: Key) -> Self {
        Self {
            key,
            mods: Mods::NONE,
        }
    }
}

/// Callback context only. Transaction effects are not supported.
#[derive(Clone, Debug, Default)]
pub struct Tx {
    key_repeat: bool,
    key_on_focused: bool,
}

impl Tx {
    pub fn key_repeat(&self) -> bool {
        self.key_repeat
    }

    pub fn key_on_focused(&self) -> bool {
        self.key_on_focused
    }
}

pub struct AppSpec<S: 'static> {
    pub title: Cow<'static, str>,
    pub size: (f32, f32),
    pub init: fn() -> S,
    pub view: View<S>,
    pub scenes: &'static [Scene<S>],
    pub on_key: Option<OnKey<S>>,
}

impl<S> AppSpec<S> {
    pub fn new(
        title: impl Into<Cow<'static, str>>,
        size: (f32, f32),
        init: fn() -> S,
        view: View<S>,
    ) -> Self {
        Self {
            title: title.into(),
            size,
            init,
            view,
            scenes: &[],
            on_key: None,
        }
    }
}
