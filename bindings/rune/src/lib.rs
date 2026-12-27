//! A source-compatible subset of Anomaly Rune, drawn by Inuit.
#![forbid(unsafe_code)]

use serde_json::{Value, json};
use std::{any::Any, borrow::Cow, collections::HashMap, marker::PhantomData};

mod motion;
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
        let taken = f(
            s.downcast_mut().expect("wrong Rune key state type"),
            event,
            tx,
        );
        if !taken {
            tx.update = KeyUpdate::Shared;
        }
        taken
    })
}

fn chain_keys(first: FocusKey, second: FocusKey) -> FocusKey {
    Box::new(move |s, event, tx| first(s, event, tx) || second(s, event, tx))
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

#[derive(Clone, Eq, Hash, PartialEq)]
enum PathPart {
    Key(Box<str>),
    Position(usize),
}

impl PathPart {
    fn of(node: &Value, position: usize) -> Self {
        match node["style"]["id"].as_str() {
            Some(key) => Self::Key(key.into()),
            None => Self::Position(position),
        }
    }
}

struct FocusScope {
    children: std::ops::Range<usize>,
    presses: std::ops::Range<usize>,
    nodes: std::ops::Range<u32>,
    id: PathPart,
    position: u32,
    group: bool,
}

struct FocusTarget {
    id: PathPart,
    handler: usize,
    preorder: u32,
    position: u32,
    scope_start: u32,
    repeated_key: bool,
    ambiguous_path: bool,
    focus_from_child_press: bool,
    collapsed: bool,
    clips_outline: bool,
    reveal: Option<runtime::Reveal>,
}

#[derive(Default)]
struct FocusCounts {
    targets: usize,
    scopes: usize,
    slots: usize,
    keyed_scroll: bool,
    scroll_targets: bool,
}

#[derive(Clone, Copy)]
enum Capture {
    Button(usize),
    FocusOnly(usize),
}

struct FocusExit {
    path: Vec<PathPart>,
    slots: Vec<(u32, u32, PathPart)>,
    older: bool,
}

#[derive(Default)]
struct FocusOrder {
    targets: Vec<FocusTarget>,
    presses: Vec<Option<PathPart>>,
    runs: Vec<FocusRun>,
    // A focusable container can enter its group's first run without joining it.
    group_entries: HashMap<usize, usize>,
    scopes: Vec<FocusScope>,
    // A passive node may become the closest focusable survivor of a lost target.
    // Keep its parent and path component, not the old view or its handlers.
    slots: Option<Vec<(u32, u32, PathPart)>>,
    scroll_path: Option<Vec<PathPart>>,
    scroll_presses: std::ops::Range<usize>,
    scroll_focus: std::ops::Range<usize>,
    // Only needed when an authored key could resemble Inuit's generated #n.
    named: Option<Vec<bool>>,
    has_unnamed: bool,
    node_count: u32,
    measure_targets: bool,
    ambiguous_press: bool,
    has_preview: bool,
}

impl FocusOrder {
    fn single_branch(&self) -> bool {
        !self.ambiguous_press
            && self
                .scopes
                .iter()
                .all(|s| s.children == (0..self.targets.len()))
    }

    fn group_target(&mut self, head: &mut Option<usize>, start: usize) {
        let runs = &mut self.runs;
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

    fn run_at(&self, i: usize) -> Option<&FocusRun> {
        self.runs
            .get(self.runs.partition_point(|r| r.end <= i))
            .filter(|r| r.start <= i)
    }

    fn parents(&self, i: usize) -> impl DoubleEndedIterator<Item = &FocusScope> {
        // Scopes close in postorder. Skip completed branches before comparing
        // the same unkeyed slot under many different parents.
        self.scopes[self.targets[i].scope_start as usize..]
            .iter()
            .filter(move |scope| scope.children.contains(&i))
    }

    fn positions(&self, i: usize) -> impl DoubleEndedIterator<Item = u32> {
        std::iter::once(self.targets[i].position).chain(self.parents(i).map(|s| s.position))
    }

    fn capture_parents(&self, capture: Capture) -> impl Iterator<Item = &PathPart> {
        let start = match capture {
            Capture::Button(i) => self.scopes.partition_point(|s| s.presses.end <= i),
            Capture::FocusOnly(i) => self.targets[i].scope_start as usize,
        };
        self.scopes[start..]
            .iter()
            .filter(move |s| match capture {
                Capture::Button(i) => s.presses.contains(&i),
                Capture::FocusOnly(i) => s.children.contains(&i),
            })
            .map(|s| &s.id)
    }

    fn remap_capture(&self, old: &Self, capture: Capture) -> Option<Capture> {
        let id = match capture {
            Capture::Button(i) => old.presses[i].as_ref()?,
            Capture::FocusOnly(i) => {
                let t = &old.targets[i];
                (!t.ambiguous_path).then_some(&t.id)?
            }
        };
        let same = |next| self.capture_parents(next).eq(old.capture_parents(capture));
        // Prefer the live handler. A focusable control can acquire its first
        // handler during the hold, or keep the hold while temporarily muted.
        if let Some(i) = self
            .presses
            .iter()
            .enumerate()
            .position(|(i, key)| key.as_ref() == Some(id) && same(Capture::Button(i)))
        {
            return Some(Capture::Button(i));
        }
        self.targets
            .iter()
            .enumerate()
            .position(|(i, t)| !t.ambiguous_path && &t.id == id && same(Capture::FocusOnly(i)))
            .map(Capture::FocusOnly)
    }

    fn find_target(&self, old: &Self, j: usize) -> Option<usize> {
        let previous = &old.targets[j];
        (0..self.targets.len()).find(|&k| {
            let target = &self.targets[k];
            target.id == previous.id
                && target.repeated_key == previous.repeated_key
                && (!target.repeated_key || target.position == previous.position)
                && self
                    .parents(k)
                    .map(|s| &s.id)
                    .eq(old.parents(j).map(|s| &s.id))
        })
    }

    fn restore(
        &self,
        old: &Self,
        i: usize,
        middle: Option<&Self>,
        exits: &[FocusExit],
    ) -> Option<usize> {
        if self.targets.is_empty() {
            None
        } else if let Some(same) = self.find_target(old, i) {
            // A collapsed control still exists. It loses focus without handing it on.
            (!self.targets[same].collapsed).then_some(same)
        } else {
            // Rank newly eligible targets by their paths in the old view.
            // A new path or an ambiguous path in either view cannot inherit focus.
            let mut paths: HashMap<_, _> = middle
                .unwrap_or(old)
                .slots
                .as_ref()?
                .iter()
                .map(|(at, parent, id)| ((*parent, id), *at))
                .collect();
            // A previously passive sibling can still win. But if new targets
            // arrive under competing parents, a partial exit history cannot
            // rank them reliably. Keep only the preceding view in that case.
            let exits = if exits.last().is_none_or(|e| !e.older) || self.single_branch() {
                exits
            } else {
                let mut parent = None;
                let mut live = vec![None; self.node_count as usize + 1];
                live[0] = Some(0);
                let mut targets = self.targets.iter().peekable();
                if !self.ambiguous_press
                    && self.slots.as_ref().is_some_and(|slots| {
                        slots.len() == self.node_count as usize
                            && slots.iter().all(|(at, up, id)| {
                                live[*at as usize] =
                                    live[*up as usize].and_then(|n| paths.get(&(n, id)).copied());
                                targets.next_if(|t| t.preorder == *at).is_none()
                                    || live[*at as usize].is_some()
                                    || parent.get_or_insert(*up) == up
                            })
                    })
                {
                    exits
                } else {
                    &exits[..exits.partition_point(|e| !e.older)]
                }
            };
            paths.extend(
                exits
                    .iter()
                    .flat_map(|e| &e.slots)
                    .map(|(at, parent, id)| ((*parent, id), *at)),
            );
            // Rune appends exiting nodes in their previous order, after the
            // live tree. A path that returned can still be a later neighbour.
            let mut remap = Vec::new();
            if let Some(live) = middle {
                remap.resize(old.node_count as usize + 1, 0);
                for (at, parent, id) in old.slots.as_ref()? {
                    remap[*at as usize] = *paths
                        .entry((remap[*parent as usize], id))
                        .or_insert(live.node_count + at);
                }
            }
            let rank = |at: u32| remap.get(at as usize).copied().unwrap_or(at);
            let lost = rank(old.targets[i].preorder);
            let home = old
                .parents(i)
                .find(|s| s.group)
                .map(|s| rank(s.nodes.start));
            let scopes: Vec<_> = old
                .parents(i)
                .map(|s| {
                    let mut range = s.nodes.clone();
                    // The scan stops at the first node outside this container,
                    // even when more of its children are exiting farther on.
                    if range.end == old.node_count + 1 {
                        for exit in exits {
                            if !s.nodes.contains(&exit.slots[0].1) {
                                break;
                            }
                            range.end = exit.slots.last().unwrap().0 + 1;
                        }
                    }
                    range
                })
                .collect();
            let independent = old.run_at(i).is_none();
            // Walk both lists backwards: scopes close in postorder, so each
            // parent arrives before its children. Visit each scope only once.
            let mut remaining = self.scopes.iter().rev().peekable();
            let mut path = Vec::<&FocusScope>::new();
            self.targets
                .iter()
                .enumerate()
                .rev()
                .filter(|(_, t)| !t.collapsed && !t.ambiguous_path)
                .filter_map(|(k, target)| {
                    while path.last().is_some_and(|s| s.children.start > k) {
                        path.pop();
                    }
                    while let Some(scope) = remaining.next_if(|s| s.children.end > k) {
                        if scope.children.start <= k {
                            path.push(scope);
                        }
                    }
                    let mut at = 0;
                    let mut group = None;
                    for scope in &path {
                        at = *paths.get(&(at, &scope.id))?;
                        if scope.group {
                            group = Some(at);
                        }
                    }
                    let at = *paths.get(&(at, &target.id))?;
                    let depth = scopes.iter().position(|range| match middle {
                        None => range.contains(&at),
                        // The backward scan starts at the appended exit, even
                        // when live siblings follow the container's subtree.
                        Some(_) if at < lost => rank(range.start) <= at,
                        Some(live) => range.contains(&at.saturating_sub(live.node_count)),
                    })?;
                    let pass = match self.run_at(k) {
                        Some(_) if home.is_some() && group == home => 0,
                        None if independent => 1,
                        _ => 2,
                    };
                    // Prefer group peers, then Tab stops, then any survivor.
                    // In each container try later nodes, then earlier nodes,
                    // ending with the parent at the start of its own range.
                    Some((pass, depth, at < lost, at.abs_diff(lost), k))
                })
                .min()
                .map(|(_, _, _, _, k)| k)
        }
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

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ScrollSpec {
    pub stick_bottom: bool,
}

pub struct El {
    node: Value,
    children: Vec<El>,
    press: Option<Press>,
    focusable: bool,
    unique_focus_key: bool,
    ambiguous_path: bool,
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
        ambiguous_path: false,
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
        ambiguous_path: false,
        focus_group: false,
        on_key_preview: None,
        on_key: None,
    }
    .font(tok::type_::BODY)
}

impl El {
    pub fn scroll(mut self, spec: ScrollSpec) -> Self {
        assert!(!spec.stick_bottom, "stick_bottom is not supported");
        assert_eq!(self.node["axis"], "column", "expected a vertical column");
        self.node["kind"] = json!("scroll");
        self
    }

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

    pub fn clip_rounded(mut self, radius: f32) -> Self {
        self.node["style"]["overflowHidden"] = json!(true);
        self.radius(radius.max(0.))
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

    /// Run this preview before any previews already installed on this element.
    pub fn chain_on_key_preview<S: 'static>(
        mut self,
        f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static,
    ) -> Self {
        let next = focus_key(f);
        self.on_key_preview = Some(match self.on_key_preview {
            Some(previous) => chain_keys(next, previous),
            None => next,
        });
        self
    }

    pub fn on_key<S: 'static>(
        mut self,
        f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static,
    ) -> Self {
        self.on_key = Some(focus_key(f));
        self
    }

    /// Run this handler if the earlier handlers on this element decline the key.
    pub fn chain_on_key<S: 'static>(
        mut self,
        f: impl Fn(&mut S, &KeyEvent, &mut Tx) -> bool + 'static,
    ) -> Self {
        let next = focus_key(f);
        self.on_key = Some(match self.on_key {
            Some(previous) => chain_keys(previous, next),
            None => next,
        });
        self
    }

    // Resolve collisions before building group runs. An existing on_key target
    // wins regardless of tree order; ambiguous presses stay pointer-only.
    fn resolve_focus_keys<'a>(
        &'a mut self,
        seen: &mut HashMap<&'a str, Option<&'a mut bool>>,
        counts: &mut FocusCounts,
    ) -> bool {
        use std::collections::hash_map::Entry;
        let mut duplicate_press = false;
        if self.focusable {
            let id = self.node["style"]["id"].as_str();
            if self.on_key.is_some()
                && let Some(key) = id
            {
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
                        duplicate_press = self.press.is_some();
                    }
                }
            } else {
                self.focusable = id.is_none() && !self.ambiguous_path;
            }
        }
        // Without Rune's duplicate-key repair, the same slot in either
        // branch would have the same path, even if only one is enabled.
        if !self.ambiguous_path && self.children.len() > 1 {
            let mut siblings = HashMap::new();
            for child in &mut self.children {
                let Some(key) = child.node["style"]["id"].as_str() else {
                    continue;
                };
                match siblings.entry(key) {
                    Entry::Vacant(slot) => {
                        slot.insert(&mut child.ambiguous_path);
                    }
                    Entry::Occupied(slot) => {
                        **slot.into_mut() = true;
                        child.ambiguous_path = true;
                    }
                }
            }
        }
        let mut interactive_child = false;
        for child in &mut self.children {
            child.ambiguous_path |= self.ambiguous_path;
            interactive_child |= child.resolve_focus_keys(seen, counts);
        }
        // Size the tables during validation. The target count is an upper
        // bound: a later duplicate can still demote the first press for a key.
        counts.targets += usize::from(self.focusable && !duplicate_press);
        counts.scopes += usize::from(interactive_child);
        counts.slots += usize::from(!self.ambiguous_path);
        if self.node["kind"] == "scroll" {
            counts.keyed_scroll |= self.node["style"]["id"].is_string();
            counts.scroll_targets |= interactive_child;
        }
        interactive_child || self.focusable || self.press.is_some()
    }

    fn lower(
        mut self,
        handlers: &mut Vec<Press>,
        order: &mut FocusOrder,
        keys: &mut Vec<KeyHandler>,
        mut group: Option<&mut Option<usize>>,
        mut parent: Option<usize>,
        (parent_node, position): (u32, usize),
    ) -> Value {
        order.node_count += 1;
        let preorder = order.node_count;
        if !self.ambiguous_path
            && let Some(slots) = &mut order.slots
        {
            slots.push((preorder, parent_node, PathPart::of(&self.node, position)));
            if self.node["kind"] == "scroll" && self.node["style"]["id"].is_string() {
                let mut path = Vec::new();
                let mut next = preorder;
                for (at, parent, part) in slots.iter().rev() {
                    if *at == next {
                        path.push(part.clone());
                        next = *parent;
                    }
                }
                path.reverse();
                order.scroll_path = Some(path);
            }
        }
        let focusable = self.focusable && (self.unique_focus_key || self.press.is_none());
        order.ambiguous_press |= self.focusable && !focusable;
        // View IR reads zero as auto. A Rune zero-size box has room only for
        // its padding, so it must not stretch into a visible focus target.
        let style = self.node.get_mut("style").unwrap();
        match style["id"].as_str() {
            None => order.has_unnamed = true,
            Some(id) if id.starts_with('#') => {
                order.named.get_or_insert_default();
            }
            _ => {}
        }
        for (size, limit) in [("width", "maxWidth"), ("height", "maxHeight")] {
            let length = style[size].as_f64();
            order.measure_targets |= focusable && length.is_none_or(|v| v <= 0.);
            if length == Some(0.) {
                style[limit] = json!(2. * style["padding"].as_f64().unwrap_or_default());
            }
        }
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
                if let Some(head) = group.as_deref_mut() {
                    order.group_target(head, order.targets.len());
                }
                order.targets.push(FocusTarget {
                    id: PathPart::of(&self.node, position),
                    handler: index,
                    preorder,
                    position: position as u32,
                    scope_start: order.scopes.len() as u32,
                    repeated_key: !self.unique_focus_key,
                    ambiguous_path: self.ambiguous_path,
                    focus_from_child_press: keys[index].handle.is_some()
                        || self.node["kind"] == "scroll",
                    collapsed: false,
                    clips_outline: self.node["style"]["overflowHidden"] == true,
                    reveal: None,
                });
            }
        }
        if let Some(press) = self.press {
            if self.node["kind"] == "text" {
                self.node["label"] = self.node["content"].take();
            } else if self.node["kind"] == "stack" && self.node["alignItems"].is_null() {
                // Preserve the stack default instead of inheriting button centering.
                self.node["alignItems"] = json!("stretch");
            }
            self.node["kind"] = json!("button");
            // A Rune press handler adds no button chrome. Override Inuit's defaults only.
            let style = self.node["style"].as_object_mut().unwrap();
            style.entry("padding").or_insert(json!(0));
            style.entry("cornerRadius").or_insert(json!(0));
            style
                .entry("backgroundColor")
                .or_insert_with(|| json!("#00000000"));
            // An ambiguous slot can be clicked in this view but cannot be
            // rematched across a rebuild, even if just one button is left.
            let id = PathPart::of(&self.node, position);
            order.presses.push((!self.ambiguous_path).then_some(id));
            self.node["onClick"] = json!(handlers.len().to_string());
            handlers.push(press);
        }
        if !self.children.is_empty() {
            let start = order.targets.len();
            let press_start = handlers.len();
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
                    child.lower(
                        handlers,
                        order,
                        keys,
                        active.as_deref_mut(),
                        parent,
                        (preorder, i),
                    )
                })
                .collect();
            if focusable && let Some(first) = head {
                order.group_entries.insert(start - 1, first);
            }
            if self.node["kind"] == "scroll" {
                order.scroll_presses = press_start..handlers.len();
                order.scroll_focus = start..order.targets.len();
            }
            if start < order.targets.len() || press_start < handlers.len() {
                order.scopes.push(FocusScope {
                    children: start..order.targets.len(),
                    presses: press_start..handlers.len(),
                    nodes: preorder..order.node_count + 1,
                    id: PathPart::of(&self.node, position),
                    position: position as u32,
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
    system_reduced: bool,
    reduced: bool,
    state: PhantomData<S>,
}

impl<S> Cx<S> {
    pub fn env(&self) -> Env {
        self.env
    }
    pub fn system_dark(&self) -> bool {
        self.env.system_dark
    }
    pub fn system_reduced_motion(&self) -> bool {
        self.system_reduced
    }
    /// Override the host preference for this view build only.
    pub fn reduced_motion(&mut self, on: bool) {
        self.reduced = on;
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

// From the broadest update to the narrowest. A chain needs the broader of its steps.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
enum KeyUpdate {
    #[default]
    Shared,
    Local,
    Live,
}

#[derive(Clone, Debug)]
struct FocusRequest {
    scope: Option<String>,
    key: String,
    ring: bool,
}

// Allocated only when the window has focus or a handler requests it.
#[derive(Clone, Debug, Default)]
struct KeyFocus {
    current: String,
    request: Option<FocusRequest>,
    blur: bool,
}

/// Key callback context and view update requests for the active window.
#[derive(Clone, Debug, Default)]
pub struct Tx {
    key_repeat: bool,
    key_on_focused: bool,
    focus: Option<Box<KeyFocus>>,
    focus_visible: bool,
    update: KeyUpdate,
}

impl Tx {
    pub fn key_repeat(&self) -> bool {
        self.key_repeat
    }

    pub fn key_on_focused(&self) -> bool {
        self.key_on_focused
    }

    /// The focused key when this event arrived, unchanged throughout its route.
    /// An unkeyed target reports `#n`, its zero-based position among siblings.
    /// This display name need not identify a unique target.
    pub fn focused(&self) -> Option<&str> {
        let key = self.focus.as_ref()?.current.as_str();
        (!key.is_empty()).then_some(key)
    }

    /// Whether focus was in keyboard mode when this event arrived.
    pub fn focus_visible(&self) -> bool {
        self.focus_visible
    }

    /// Focus the named element or its first focusable descendant in the new view.
    pub fn focus(&mut self, key: impl Into<String>, ring: bool) {
        self.focus.get_or_insert_default().request = Some(FocusRequest {
            scope: None,
            key: key.into(),
            ring,
        });
    }

    /// Like `focus`, but only for elements below an ancestor keyed `scope`.
    pub fn focus_in(&mut self, scope: impl Into<String>, key: impl Into<String>, ring: bool) {
        self.focus.get_or_insert_default().request = Some(FocusRequest {
            scope: Some(scope.into()),
            key: key.into(),
            ring,
        });
    }

    /// Drop focus after this event unless the same transaction requests focus.
    pub fn blur(&mut self) {
        self.focus.get_or_insert_default().blur = true;
    }

    /// Skip the view rebuild for the handled key itself, not for a focus request.
    pub fn live_only(&mut self) {
        self.update = KeyUpdate::Live;
    }

    /// Limit the update to this window. Its view still rebuilds unless live-only.
    pub fn local_only(&mut self) {
        self.update = self.update.max(KeyUpdate::Local);
    }

    pub fn stays_local(&self) -> bool {
        self.update != KeyUpdate::Shared
    }

    /// Run a step with fresh update flags. Both steps must agree to skip the view.
    pub fn chain_step<R>(&mut self, f: impl FnOnce(&mut Self) -> R) -> R {
        let previous = std::mem::take(&mut self.update);
        let result = f(self);
        self.update = previous.min(self.update);
        result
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
