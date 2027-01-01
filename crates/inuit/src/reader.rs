//! Bridge from loop scopes to opaque, screen-local reader actions. Only
//! identities in the last published tree may lend their number to a frame.
use inuit_core::tree::Row;
use inuit_inaug::ReaderRetention;
use serde_json::Value;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

#[derive(Clone, Hash, PartialEq)]
enum Item<T> {
    Key(&'static str, T),
    Position(usize),
}

impl PartialEq<Item<&Value>> for Item<Value> {
    fn eq(&self, other: &Item<&Value>) -> bool {
        match (self, other) {
            (Item::Key(a, x), Item::Key(b, y)) => a == b && x == *y,
            (Item::Position(a), Item::Position(b)) => a == b,
            _ => false,
        }
    }
}

#[derive(Clone, Hash, Eq, PartialEq)]
enum Part {
    Link(Box<str>),
    RepeatedLink(usize),
    Position(usize),
}

// Inputs have a single part. Their spoken name can follow the text being edited.
#[derive(Clone, PartialEq)]
pub(super) struct EditorKey {
    template: Box<[u32]>,
    items: Box<[Item<Value>]>,
}

#[derive(Clone)]
struct Identity {
    template: Box<[u32]>,
    items: Box<[Item<Value>]>,
    part: Part,
    name: String,
    event: Box<str>,
}

// Hash the same fields for stored actions and borrowed probes. Only a miss
// needs to own the row's keys, template and event.
#[derive(Hash)]
struct Key<'a, T> {
    template: &'a [u32],
    items: &'a [Item<T>],
    part: &'a Part,
    name: &'a str,
    event: &'a str,
}

impl Identity {
    fn same_target(&self, key: &Key<'_, &Value>) -> bool {
        &self.part == key.part && self.template.as_ref() == key.template && self.items.as_ref() == key.items
    }
}

#[derive(Clone)]
struct Entry {
    index: usize,
    identity: Identity,
    keyed: usize,
    id: u64,
}

// One slot per old action, with no empty identity-sized buckets. The head
// for bucket i shares storage with the i-th action, whatever its hash.
struct Slot {
    head: usize,
    next: usize,
    action: Option<Entry>,
}

struct Suffix {
    hash: RandomState,
    slots: Vec<Slot>,
}

impl Suffix {
    fn new(old: std::vec::Drain<'_, Entry>) -> Self {
        let hash = RandomState::new();
        let mut slots = Vec::with_capacity(old.len());
        slots.resize_with(old.len(), || Slot { head: usize::MAX, next: usize::MAX, action: None });
        for (i, entry) in old.enumerate() {
            let Identity { template, items, part, name, event } = &entry.identity;
            let bucket = hash.hash_one(Key { template, items, part, name, event }) as usize % slots.len();
            slots[i].next = std::mem::replace(&mut slots[bucket].head, i);
            slots[i].action = Some(entry);
        }
        Self { hash, slots }
    }

    fn take(&mut self, key: &Key<'_, &Value>) -> Option<(Identity, u64)> {
        let bucket = self.hash.hash_one(key) as usize % self.slots.len();
        let mut i = self.slots[bucket].head;
        while let Some(slot) = self.slots.get_mut(i) {
            if slot.action.as_ref().is_some_and(|entry| {
                let old = &entry.identity;
                old.same_target(key) && old.name == key.name && old.event.as_ref() == key.event
            }) {
                return slot.action.take().map(|entry| (entry.identity, entry.id));
            }
            i = slot.next;
        }
        None
    }
}

#[derive(Default)]
pub(super) struct Readers {
    pub(super) changed: bool,
    last: Vec<Entry>,
    first: Vec<usize>,
    next: u64,
}

// Before any movement the slot still owns its template, scope and part.
// It can also lend its name or event until a pass replaces that string.
struct Edit {
    at: usize,
    index: usize,
    id: u64,
    name: Option<Box<str>>,
    event: Option<Box<str>>,
}

// A hit pass may change the reader before a later pass fails. Remember
// the original order only on divergence. Moving an action need not copy it.
pub(super) struct Published {
    pub(super) ring: Option<super::fields::Ring>,
    pub(super) editor: Option<Box<super::fields::SavedEditor>>,
    len: usize,
    nodes: usize,
    next: u64,
    changed: bool,
    order: Vec<(usize, u64)>,
    edits: Vec<Edit>,
    retired: Vec<Entry>,
}

impl Published {
    fn remember(&mut self, entries: &[Entry], from: usize) {
        if self.len != 0 && self.order.is_empty() {
            self.order = entries[..self.len].iter().map(|e| (e.index, e.id)).collect();
            for edit in &self.edits {
                self.order[edit.at] = (edit.index, edit.id);
            }
            // A suffix move leaves earlier slots available for rollback. Check
            // once; a second move or string replacement takes ownership below.
            if self.edits.iter().all(|edit| edit.at < from) { return; }
        }
        if !self.edits.is_empty() {
            for edit in self.edits.drain(..) {
                let entry = &entries[edit.at];
                let current = &entry.identity;
                let identity = Identity {
                    template: current.template.clone(), items: current.items.clone(), part: current.part.clone(),
                    name: edit.name.map_or_else(|| current.name.clone(), String::from),
                    event: edit.event.unwrap_or_else(|| current.event.clone()),
                };
                self.retired.push(Entry { index: edit.index, id: edit.id, keyed: entry.keyed, identity });
            }
        }
    }

    fn retire(&mut self, entries: &[Entry], at: usize, same_name: bool, same_event: bool) {
        let entry = &entries[at];
        if entry.id <= self.next {
            if self.order.is_empty() {
                self.edits.push(Edit {
                    at, index: entry.index, id: entry.id,
                    name: (!same_name).then(|| entry.identity.name.as_str().into()),
                    event: (!same_event).then(|| entry.identity.event.clone()),
                });
            } else {
                self.retired.push(entry.clone());
            }
        } else if (!same_name || !same_event) && at < self.len {
            // This pass could replace a string borrowed by an earlier edit.
            self.remember(entries, at);
        }
    }
}

fn keys<'a>(data: &'a Value, list: &str) -> Option<Vec<Option<(&'static str, &'a Value)>>> {
    let mut value = data;
    for step in list.split('.') {
        let (name, index) = inuit_core::lower::parse_step(step)?;
        if !name.is_empty() { value = value.get(name)?; }
        if let Some(index) = index { value = value.get(index)?; }
    }
    let rows = value.as_array()?;
    let mut seen = HashMap::new();
    let keys: Vec<_> = rows.iter().map(|row| {
        ["id", "key"].into_iter().find_map(|field| {
            let v = row.get(field)?;
            (v.is_i64() || v.is_u64() || v.as_str().is_some_and(|s| !s.is_empty())).then_some((field, v))
        })
    }).collect();
    let mut unique: Vec<_> = keys.iter().enumerate().map(|(i, key)| {
        key.map_or(rows.len(), |k| *seen.entry(k).or_insert(i))
    }).collect();
    inuit_inaug::reader_unique_in_place(&mut unique);
    Some(keys.into_iter().zip(unique).map(|(key, valid)| key.filter(|_| valid == 1)).collect())
}

// An unlabelled input borrows its key as its spoken name. Inside a list
// that key can be an address like rows[1], which changes on reorder.
fn identity_name(frame: &super::Frame<'_>, index: usize) -> String {
    let node = &frame.screen.nodes[index];
    if node.role == inuit_core::tree::Role::Input && std::ptr::eq(node.name, node.key) {
        String::new()
    } else {
        super::label_of(&frame.screen, index)
    }
}

impl Readers {
    pub fn published(&self) -> Published {
        Published { ring: None, editor: None, len: self.last.len(), nodes: self.first.len(), next: self.next,
            changed: self.changed, order: Vec::new(), edits: Vec::new(), retired: Vec::new() }
    }

    pub fn restore(&mut self, published: Published) {
        // Never recycle a number seen by an in-flight press. The application
        // data can still be pending, so retry the original retention policy.
        self.changed |= published.changed;
        for edit in published.edits {
            let entry = &mut self.last[edit.at];
            entry.index = edit.index;
            entry.id = edit.id;
            if let Some(event) = edit.event { entry.identity.event = event; }
            if let Some(name) = edit.name {
                entry.identity.name = name.into();
            } else {
                // Match a restored clone even for a name built from many children.
                entry.identity.name.shrink_to_fit();
            }
        }
        if published.order.is_empty() {
            self.last.truncate(published.len);
        } else {
            self.last.retain(|e| e.id <= published.next);
            self.last.extend(published.retired);
            // Index numbers, not whole identities, while recovering from a full arena.
            let positions: HashMap<_, _> = published.order.iter().enumerate().map(|(i, &(_, id))| (id, i)).collect();
            self.last.sort_unstable_by_key(|e| positions[&e.id]);
            for (entry, (index, _)) in self.last.iter_mut().zip(published.order) { entry.index = index; }
        }
        self.first.clear();
        self.first.resize(published.nodes, usize::MAX);
        for (at, entry) in self.last.iter().enumerate().rev() { self.first[entry.index] = at; }
        super::trim_tree_buffer(&mut self.last);
        super::trim_tree_buffer(&mut self.first);
    }

    pub fn id(&self, index: usize, part: usize) -> Option<u64> {
        self.action(index, part).map(|(id, _)| id)
    }

    pub fn editor(&self, index: usize) -> Option<EditorKey> {
        let entry = self.last.get(*self.first.get(index)?)?;
        let row = &entry.identity;
        // A position alone cannot identify the same item across set_data.
        if !inuit_inaug::reader_keep(self.changed, row.items.len(), entry.keyed) {
            return None;
        }
        Some(EditorKey {
            template: row.template.clone(),
            items: row.items.clone(),
        })
    }

    pub fn editor_target(&self, key: &EditorKey) -> Option<usize> {
        self.last
            .iter()
            .find(|entry| {
                entry.identity.template == key.template && entry.identity.items == key.items
            })
            .map(|entry| entry.index)
    }

    pub fn action(&self, index: usize, part: usize) -> Option<(u64, &str)> {
        let start = *self.first.get(index)?;
        self.last.get(start.checked_add(part)?).map(|entry| (entry.id, entry.identity.event.as_ref()))
    }

    pub fn can_save(&self, index: usize, part: usize) -> bool {
        let identity = &self.last[self.first[index] + part].identity;
        !identity.items.is_empty() || !matches!(identity.part, Part::RepeatedLink(_))
    }

    pub fn target(&self, id: u64) -> Option<(usize, usize)> {
        let offset = self.last.iter().position(|entry| entry.id == id)?;
        let index = self.last[offset].index;
        Some((index, offset - self.first[index]))
    }

    pub fn frame(&mut self, data: &Value, frame: &super::Frame<'_>, published: &mut Published) -> &Self {
        let changed = std::mem::take(&mut self.changed);
        published.changed |= changed;
        // Direct binding excludes inline runs, event edits and structural
        // changes. Layout invalidates every ancestor of edited text.
        let Some(rows) = frame.rows else {
            for at in 0..self.last.len() {
                let entry = &self.last[at];
                let name = (!frame.rebound[entry.index].reused()).then(|| identity_name(frame, entry.index));
                if !inuit_inaug::reader_keep(changed, entry.identity.items.len(), entry.keyed)
                    || name.as_ref().is_some_and(|s| s != &entry.identity.name) {
                    published.retire(&self.last, at, name.is_none(), true);
                    let entry = &mut self.last[at];
                    if let Some(name) = name { entry.identity.name = name; }
                    self.next += 1;
                    entry.id = self.next;
                }
            }
            return self;
        };
        let mut previous = None;
        let mut deferred = false;
        let mut offset = 0;
        if rows.len() > self.last.capacity() { self.last.reserve(rows.len().next_power_of_two() - self.last.len()); }
        self.first.clear();
        if !rows.is_empty() { self.first.resize(frame.screen.nodes.len(), usize::MAX); }
        let mut lists = HashMap::new();
        let mut unscoped = HashMap::new();
        for row in rows {
            if row.items.is_empty() && let Some(groups) = frame.reading_groups(row.index) {
                super::links::repeated(groups, &mut unscoped);
            }
        }
        let mut repeated = HashMap::new();
        let mut scope = Vec::new();
        for &Row { index, template, items } in rows {
            let node = &frame.screen.nodes[index];
            self.first[index] = offset;
            // All spoken parts share the row's scope. Borrow the keys until
            // we know the previous entry cannot be used in place.
            scope.clear();
            let mut keyed = 0;
            for &(list, position) in items {
                let keys = lists.entry(list).or_insert_with(|| keys(data, list).unwrap_or_default());
                let key = keys.get(position).copied().flatten();
                keyed += usize::from(key.is_some());
                scope.push(key.map_or(Item::Position(position), |(field, value)| Item::Key(field, value)));
            }
            let retention = inuit_inaug::reader_retention(changed, items.len(), keyed);
            let mut add = |target: Part, name: String, event: &str| {
                let keep = match target {
                    Part::RepeatedLink(_) => retention == ReaderRetention::All,
                    Part::Link(_) | Part::Position(_) => retention != ReaderRetention::None,
                };
                let at = offset;
                offset += 1;
                let key = Key { template, items: &scope, part: &target, name: &name, event };
                if let [old, rest @ ..] = &self.last[at..] {
                    let prior = &old.identity;
                    let same = prior.same_target(&key);
                    if same {
                        let same_event = prior.event.as_ref() == event;
                        if keep && same_event && prior.name == name {
                            if old.index != index {
                                published.remember(&self.last, at);
                                self.last[at].index = index;
                            }
                            return;
                        }
                        // Links sharing a key can trade places within a node.
                        // Only retire in place if neither side can still move.
                        // After a branch switch, keep moving whole actions
                        // instead of cloning old labels and events for rollback.
                        if !deferred && (!matches!(target, Part::Link(_)) || (node.inline.len() == 1
                            && rest.first().is_none_or(|next| next.index != old.index))) {
                            published.retire(&self.last, at, prior.name == name, same_event);
                            let old = &mut self.last[at];
                            old.index = index;
                            old.identity.name = name;
                            if !same_event { old.identity.event = event.into(); }
                            self.next += 1;
                            old.id = self.next;
                            return;
                        }
                    }
                    published.remember(&self.last, at);
                    // Lower marks the other arm of the same conditional with
                    // the high bit. For one uniquely keyed item the arms cannot
                    // coexist, so neither action can match later in the list.
                    let replace = keyed == 1 && scope.len() == 1
                        && matches!(target, Part::Position(_)) && prior.part == target
                        && prior.items.as_ref() == scope.as_slice()
                        && ((deferred && same) || prior.template.iter().zip(template).find(|(a, b)| a != b)
                            .is_some_and(|(a, b)| a ^ b == 1 << 31));
                    if replace {
                        deferred = true;
                    } else {
                        previous = Some(Suffix::new(self.last.drain(at..)));
                    }
                }
                let (identity, id) = if keep && let Some(action) = previous.as_mut().and_then(|old| old.take(&key)) {
                    action
                } else {
                    let items = scope.iter().map(|item| match *item {
                        Item::Key(field, value) => Item::Key(field, value.clone()),
                        Item::Position(position) => Item::Position(position),
                    }).collect();
                    let identity = Identity { template: template.into(), items, part: target, name, event: event.into() };
                    self.next += 1;
                    (identity, self.next)
                };
                let entry = Entry { index, identity, keyed, id };
                if let Some(slot) = self.last.get_mut(at) {
                    // A branch switch leaves its slot in place. Move the old
                    // action into the same rollback buffer as any later suffix.
                    let old = std::mem::replace(slot, entry);
                    if old.id <= published.next { published.retired.push(old); }
                } else {
                    self.last.push(entry);
                }
            };
            if let Some(groups) = frame.reading_groups(index) {
                let duplicates = if items.is_empty() { &unscoped } else {
                    repeated.clear();
                    if node.inline.len() > 1 {
                        super::links::repeated(groups.clone(), &mut repeated);
                    }
                    &repeated
                };
                for (i, (_, group, text)) in groups.enumerate() {
                    if let Some(link) = group[0].link {
                        let part = if duplicates.get(&(link.path, text, link.event)) == Some(&true) {
                            Part::RepeatedLink(i)
                        } else {
                            Part::Link(link.key.into())
                        };
                        add(part, text.into(), link.event);
                    } else {
                        add(Part::Position(i), text.into(), node.event);
                    }
                }
            } else {
                add(Part::Position(0), identity_name(frame, index), node.event);
            }
        }
        if let Some(suffix) = previous {
            published.retired.extend(suffix.slots.into_iter().filter_map(|s| s.action).filter(|e| e.id <= published.next));
        } else if offset < self.last.len() {
            published.remember(&self.last, offset);
            published.retired.extend(self.last.drain(offset..).filter(|e| e.id <= published.next));
        }
        super::trim_tree_buffer(&mut self.last);
        super::trim_tree_buffer(&mut self.first);
        self
    }
}
