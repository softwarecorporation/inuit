//! Bridge from loop scopes to opaque, screen-local reader actions. Only
//! identities in the last published tree may lend their number to a frame.
use inuit_core::tree::Row;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Hash, Eq, PartialEq)]
enum Item {
    Key(&'static str, Value),
    Position(usize),
}

#[derive(Hash, Eq, PartialEq)]
struct Identity {
    template: Vec<u32>,
    items: Vec<Item>,
    part: usize,
    name: String,
    event: String,
}

struct Entry {
    index: usize,
    identity: Identity,
    keyed: usize,
    id: u64,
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
    let first: Vec<_> = keys.iter().enumerate().map(|(i, key)| {
        key.map_or(rows.len(), |k| *seen.entry(k).or_insert(i))
    }).collect();
    let mut unique = vec![0; rows.len()];
    inuit_inaug::reader_unique(&first, &mut unique);
    Some(keys.into_iter().zip(unique).map(|(key, valid)| key.filter(|_| valid == 1)).collect())
}

impl Readers {
    pub fn changed(&mut self) { self.changed = true; }

    pub fn id(&self, index: usize, part: usize) -> Option<u64> {
        let start = *self.first.get(index)?;
        self.last.get(start.checked_add(part)?).map(|entry| entry.id)
    }

    pub fn target(&self, id: u64) -> Option<(usize, usize)> {
        self.last.iter().find(|entry| entry.id == id).map(|e| (e.index, e.identity.part))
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
        let mut previous: HashMap<_, _> = self.last.drain(..).map(|e| (e.identity, e.id)).collect();
        self.first.clear();
        if !rows.is_empty() { self.first.resize(frame.screen.nodes.len(), usize::MAX); }
        let mut lists = HashMap::new();
        for &Row { index, template, items } in rows {
            let node = &frame.screen.nodes[index];
            self.first[index] = self.last.len();
            let mut add = |part, name: String, event: &str| {
                let mut keyed = 0;
                let items: Vec<_> = items.iter().map(|&(list, position)| {
                    let keys = lists.entry(list).or_insert_with(|| keys(data, list).unwrap_or_default());
                    match keys.get(position).copied().flatten() {
                        Some((field, value)) => { keyed += 1; Item::Key(field, value.clone()) }
                        None => Item::Position(position),
                    }
                }).collect();
                let keep = inuit_inaug::reader_keep(changed, items.len(), keyed);
                let identity = Identity { template: template.to_vec(), items, part, name, event: event.into() };
                let id = previous.remove(&identity).filter(|_| keep).unwrap_or_else(|| { self.next += 1; self.next });
                self.last.push(Entry { index, identity, keyed, id });
            };
            if let Some(groups) = frame.reading_groups(index) {
                for (i, (_, group, text)) in groups.enumerate() {
                    add(i, text.into(), group[0].link.map_or("", |link| link.event));
                }
            } else {
                add(0, super::label_of(&frame.screen, index), node.event);
            }
        }
        self
    }
}
