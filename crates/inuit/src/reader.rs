//! Bridge from loop scopes to opaque, screen-local reader actions. Only
//! identities in the last published tree may lend their number to a frame.
use inuit_core::tree::Row;
use serde_json::Value;
use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};

#[derive(Hash, Eq, PartialEq)]
enum Item {
    Key(&'static str, Value),
    Position(usize),
}

#[derive(Hash, Eq, PartialEq)]
enum Part {
    Link(Box<str>),
    RepeatedLink(usize),
    Position(usize),
}

#[derive(Hash, Eq, PartialEq)]
struct Identity {
    template: Vec<u32>,
    items: Vec<Item>,
    part: Part,
    name: String,
    event: Box<str>,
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
            let bucket = hash.hash_one(&entry.identity) as usize % slots.len();
            slots[i].next = std::mem::replace(&mut slots[bucket].head, i);
            slots[i].action = Some((entry.identity, entry.id));
        }
        Self { hash, slots }
    }

    fn take(&mut self, identity: &Identity) -> Option<(Identity, u64)> {
        let bucket = self.hash.hash_one(identity) as usize % self.slots.len();
        let mut i = self.slots[bucket].head;
        while let Some(slot) = self.slots.get_mut(i) {
            if slot.action.as_ref().is_some_and(|(old, _)| old == identity) {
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
        let mut probe = (Vec::new(), Vec::new());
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
                scope.push((position, key));
            }
            let eligible = inuit_inaug::reader_keep(changed, items.len(), keyed);
            let mut add = |target: Part, name: String, event: &str| {
                // A repeated anchor has a position only within unchanged data.
                // Its distinct variant also prevents a match in either direction
                // when a unique anchor becomes ambiguous or vice versa.
                let keep = eligible && !(changed && matches!(target, Part::RepeatedLink(_)));
                let at = offset;
                offset += 1;
                if let [old, rest @ ..] = &mut self.last[at..] {
                    let prior = &mut old.identity;
                    if prior.part == target && prior.template == template && prior.items.len() == scope.len()
                        && prior.items.iter().zip(&scope).all(|(old, &(position, key))| match old {
                            Item::Key(field, value) => key == Some((*field, value)),
                            Item::Position(i) => key.is_none() && *i == position,
                        }) {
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
                let (mut items, mut path) = std::mem::take(&mut probe);
                items.clear();
                items.reserve_exact(scope.len());
                items.extend(scope.iter().map(|&(position, key)| match key {
                    Some((field, value)) => Item::Key(field, value.clone()),
                    None => Item::Position(position),
                }));
                path.clear();
                path.reserve_exact(template.len());
                path.extend_from_slice(template);
                let identity = Identity { template: path, items, part: target, name, event: event.into() };
                let (identity, id) = if keep && let Some(action) = previous.as_mut().and_then(|old| old.take(&identity)) {
                    probe = (identity.items, identity.template);
                    action
                } else {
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
