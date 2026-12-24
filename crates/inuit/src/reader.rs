//! Bridge from loop scopes to opaque, screen-local reader actions. Only
//! identities in the last published tree may lend their number to a frame.
use inuit_core::tree::Row;
use inuit_inaug::ReaderRetention;
use serde_json::Value;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

#[derive(Hash)]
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

#[derive(Hash, Eq, PartialEq)]
enum Part {
    Link(Box<str>),
    RepeatedLink(usize),
    Position(usize),
}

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
    action: Option<(Identity, u64)>,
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
            slots[i].action = Some((entry.identity, entry.id));
        }
        Self { hash, slots }
    }

    fn take(&mut self, key: &Key<'_, &Value>) -> Option<(Identity, u64)> {
        let bucket = self.hash.hash_one(key) as usize % self.slots.len();
        let mut i = self.slots[bucket].head;
        while let Some(slot) = self.slots.get_mut(i) {
            if slot.action.as_ref().is_some_and(|(old, _)| {
                old.same_target(key) && old.name == key.name && old.event.as_ref() == key.event
            }) {
                return slot.action.take();
            }
            i = slot.next;
        }
        None
    }
}

#[derive(Default)]
pub(super) struct Readers {
    changed: bool,
    last: Vec<Entry>,
    first: Vec<usize>,
    next: u64,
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

impl Readers {
    pub fn changed(&mut self) { self.changed = true; }

    pub fn id(&self, index: usize, part: usize) -> Option<u64> {
        let start = *self.first.get(index)?;
        self.last.get(start.checked_add(part)?).map(|entry| entry.id)
    }

    pub fn target(&self, id: u64) -> Option<(usize, usize)> {
        let offset = self.last.iter().position(|entry| entry.id == id)?;
        let index = self.last[offset].index;
        Some((index, offset - self.first[index]))
    }

    pub fn frame(&mut self, data: &Value, frame: &super::Frame<'_>) -> &Self {
        let changed = std::mem::take(&mut self.changed);
        // Direct binding excludes inline runs, event edits and structural
        // changes. Layout invalidates every ancestor of edited text.
        let Some(rows) = frame.rows else {
            for entry in &mut self.last {
                let mut retire = !inuit_inaug::reader_keep(changed, entry.identity.items.len(), entry.keyed);
                if !frame.rebound[entry.index].reused() {
                    let name = super::label_of(&frame.screen, entry.index);
                    retire |= entry.identity.name != name;
                    entry.identity.name = name;
                }
                if retire {
                    self.next += 1;
                    entry.id = self.next;
                }
            }
            return self;
        };
        let mut previous = None;
        let mut offset = 0;
        if rows.len() > self.last.capacity() { self.last.reserve(rows.len().next_power_of_two() - self.last.len()); }
        self.first.clear();
        if !rows.is_empty() { self.first.resize(frame.screen.nodes.len(), usize::MAX); }
        let mut lists = HashMap::new();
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
                if let [old, rest @ ..] = &mut self.last[at..] {
                    let prior = &mut old.identity;
                    if prior.same_target(&key) {
                        let same_event = prior.event.as_ref() == event;
                        if keep && same_event && prior.name == name {
                            old.index = index;
                            return;
                        }
                        // Links sharing a key can trade places within a node.
                        // Only retire in place if neither side can still move.
                        if !matches!(target, Part::Link(_)) || (node.inline.len() == 1
                            && rest.first().is_none_or(|next| next.index != old.index)) {
                            old.index = index;
                            prior.name = name;
                            if !same_event { prior.event = event.into(); }
                            self.next += 1;
                            old.id = self.next;
                            return;
                        }
                    }
                    // Only the unmatched suffix can still lend an action.
                    previous = Some(Suffix::new(self.last.drain(at..)));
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
                self.last.push(Entry { index, identity, keyed, id });
            };
            if let Some(groups) = frame.reading_groups(index) {
                // Count spoken groups, not the styled runs of one anchor.
                repeated.clear();
                if node.inline.len() > 1 {
                    for (_, group, text) in groups.clone() {
                        if let Some(link) = group[0].link {
                            repeated.entry((link.key, text, link.event)).and_modify(|v| *v = true).or_insert(false);
                        }
                    }
                }
                for (i, (_, group, text)) in groups.enumerate() {
                    if let Some(link) = group[0].link {
                        let part = if repeated.get(&(link.key, text, link.event)) == Some(&true) {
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
                add(Part::Position(0), super::label_of(&frame.screen, index), node.event);
            }
        }
        self.last.truncate(offset);
        super::trim_tree_buffer(&mut self.last);
        super::trim_tree_buffer(&mut self.first);
        self
    }
}
