use super::{half, invalid, take, word};
use crate::{Input, Key};
use crate::linux::{Host, compose::Pending};
use std::io::{self, Read};

pub(super) struct Keyboard {
    keys: [u8; 2],
    symbols: [[u32; 2]; 256],
    xkb: Option<Map>,
    group: u32,
    pending: Pending,
    consumed: [bool; 256],
    down: Option<[bool; 256]>,
    held: Vec<(u32, &'static str)>,
}

impl Keyboard {
    pub(super) fn new(keys: [u8; 2], detectable_repeat: bool) -> Self {
        Self { keys, symbols: [[0; 2]; 256], xkb: None, group: 0, pending: Pending::None,
            consumed: [false; 256], down: detectable_repeat.then_some([false; 256]), held: vec![] }
    }

    pub(super) fn mapping(&mut self, input: &mut impl Read, columns: u8, count: u32) -> io::Result<bool> {
        let [first, last] = self.keys;
        if columns == 0 || count != u32::from(last - first + 1) * u32::from(columns) {
            return Err(invalid("invalid X11 GetKeyboardMapping reply"));
        }
        let mut bytes = vec![0; count as usize * 4];
        input.read_exact(&mut bytes)?;
        // X11 may repeat the current map after the first key press.
        let mut changed = false;
        for (code, row) in (first..=last).zip(bytes.chunks_exact(usize::from(columns) * 4)) {
            let plain = word(row, 0);
            let shift = if columns > 1 { word(row, 4) } else { 0 };
            let symbols = [plain, if shift == 0 { plain } else { shift }];
            if self.symbols[usize::from(code)] != symbols {
                changed = true;
                self.symbols[usize::from(code)] = symbols;
            }
        }
        if changed { self.pending.reset(); }
        Ok(changed)
    }

    pub(super) fn xkb_mapping(&mut self, input: &mut impl Read, header: &[u8; 32]) -> io::Result<bool> {
        let map = Map::read(input, header)?;
        if self.xkb.as_ref() == Some(&map) { return Ok(false); }
        self.pending.reset();
        Ok(self.xkb.replace(map).is_some())
    }

    pub(super) fn keymap(&mut self, bits: &[u8; 32]) {
        // KeymapNotify omits keycodes 0..7, leaving the opcode at byte 0.
        if let Some(down) = &mut self.down {
            for i in 8..256 {
                down[i] = bits[i / 8] & (1 << (i % 8)) != 0;
            }
        }
    }

    pub(super) fn focus_out(&mut self, input: &mut Vec<Input>) {
        self.pending.reset();
        self.consumed.fill(false);
        if let Some(down) = &mut self.down { down.fill(false); }
        while let Some((_, modifier)) = self.held.pop() {
            self.held.retain(|&(_, name)| name != modifier);
            input.push(Input::Key(Key::Modifier { modifier, pressed: false }));
        }
    }

    pub(super) fn key<F: crate::linux::host::WindowFrames + ?Sized>(&mut self, host: &mut Host<F>, code: u32, pressed: bool, mods: u32) {
        let group = (mods >> 13) & 3;
        if self.group != group {
            host.cancel_keys();
            self.pending.reset();
            self.group = group;
        }
        let index = code as usize + 8;
        // With detectable repeat, only a physical release ends a press.
        let repeat = self.down.as_mut().is_some_and(|down| std::mem::replace(&mut down[index], pressed) && pressed);
        // The server repeats presses. Match Wayland: a key that produced no
        // input (Compose prefix or cancellation) stays silent until release.
        if pressed && self.consumed[index] {
            return;
        }
        let sym = if let Some(map) = &self.xkb {
            map.symbol(index, group as usize, mods as u8)
        } else {
            let [plain, shifted] = self.symbols[index];
            let caps = mods & 2 != 0 && (97..=122).contains(&plain) && shifted == plain - 32;
            if (mods & 1 != 0) ^ caps { shifted } else { plain }
        };
        let start = host.input.len();
        if !repeat { host.physical_key(code, pressed, mods, sym, &self.pending); }
        self.pending.key(host, code, pressed, mods, sym);
        self.consumed[index] = pressed && host.input.len() == start;
        // Left and right keys share one logical modifier. Track only delivered
        // transitions, not the X11 mask, which includes toggles and AltGr.
        if let [Input::Key(Key::Modifier { modifier, .. })] = host.input[start..]
            && modifier != "caps-lock"
        {
            let was_down = self.held.iter().any(|&(_, name)| name == modifier);
            self.held.retain(|&(key, _)| key != code);
            if pressed {
                self.held.push((code, modifier));
            }
            if was_down == self.held.iter().any(|&(_, name)| name == modifier) {
                host.input.pop();
            }
        }
        if repeat {
            host.repeats.extend(start..host.input.len());
        }
    }
}

#[derive(PartialEq)]
struct Map {
    types: Vec<KeyType>,
    keys: Vec<Symbols>,
    values: Vec<u32>,
}

#[derive(PartialEq)]
struct KeyType {
    mask: u8,
    width: u8,
    levels: Vec<(u8, u8)>,
}

#[derive(Clone, Default, PartialEq)]
struct Symbols {
    types: [u8; 4],
    info: u8,
    width: u8,
    start: usize,
}

impl Map {
    fn read(input: &mut impl Read, header: &[u8; 32]) -> io::Result<Self> {
        let words = word(header, 4) as usize;
        let first = usize::from(header[17]);
        let nkeys = usize::from(header[20]);
        let ntypes = usize::from(header[15]);
        let total = usize::from(half(header, 18));
        // Two remaining header words, two per descriptor and one per symbol.
        // Only type entries vary: two words plus an optional preserve word.
        let fixed = 2 + 2 * (ntypes + nkeys) + total;
        if !(fixed..=fixed + ntypes * 255 * 3).contains(&words)
            || half(header, 12) != 3 || header[14] != 0 || header[15] != header[16] || first + nkeys > 256
        {
            return Err(invalid("invalid XkbGetMap reply"));
        }
        let mut bytes = vec![0; words * 4];
        input.read_exact(&mut bytes)?;
        let mut data = &bytes[8..];
        let mut types = Vec::with_capacity(ntypes);
        for _ in 0..ntypes {
            let ty = take(&mut data, 8)?;
            if ty[4] == 0 { return Err(invalid("empty XKB key type")); }
            let count = usize::from(ty[5]);
            // The server has already resolved virtual modifiers (including
            // LevelThree) to real event masks. Ignore inactive entries.
            let mut levels = Vec::with_capacity(count);
            for entry in take(&mut data, count * 8)?.chunks_exact(8) {
                if entry[2] >= ty[4] { return Err(invalid("invalid XKB level")); }
                if entry[0] != 0 {
                    levels.push((entry[1], entry[2]));
                }
            }
            if ty[6] != 0 { take(&mut data, count * 4)?; }
            types.push(KeyType { mask: ty[0], width: ty[4], levels });
        }
        let mut keys = vec![Symbols::default(); 256];
        let mut values = Vec::with_capacity(total);
        for key in &mut keys[first..first + nkeys] {
            let desc = take(&mut data, 8)?;
            let groups = usize::from(desc[4] & 15);
            let count = usize::from(half(desc, 6));
            if groups > 4 || desc[4] & 0xc0 == 0xc0 || count != groups * usize::from(desc[5])
                || values.len() + count > total
                || desc[..groups].iter().any(|&i| types.get(usize::from(i)).is_none_or(|ty| ty.width > desc[5]))
            {
                return Err(invalid("invalid XKB symbol map"));
            }
            key.types.copy_from_slice(&desc[..4]);
            key.info = desc[4];
            key.width = desc[5];
            key.start = values.len();
            values.extend(take(&mut data, count * 4)?.chunks_exact(4).map(|s| word(s, 0)));
        }
        if !data.is_empty() || values.len() != total {
            return Err(invalid("wrong XKB symbol count"));
        }
        Ok(Self { types, keys, values })
    }

    fn symbol(&self, code: usize, mut group: usize, mods: u8) -> u32 {
        let key = &self.keys[code];
        let groups = usize::from(key.info & 15);
        if groups == 0 { return 0; }
        if group >= groups {
            group = match key.info & 0xc0 {
                0x40 => groups - 1,
                0x80 => usize::from((key.info >> 4) & 3),
                _ => group % groups,
            };
            if group >= groups { group = 0; }
        }
        let ty = &self.types[usize::from(key.types[group])];
        let level = ty.levels.iter().find(|&&(mask, _)| mask == mods & ty.mask).map_or(0, |&(_, level)| level);
        self.values[key.start + group * usize::from(key.width) + usize::from(level)]
    }
}

#[test]
fn xkb_uses_the_server_modifier_and_group_policy() {
    let mut header = [0; 32];
    header[4] = 12;
    header[12..21].copy_from_slice(&[3, 0, 0, 1, 1, 24, 4, 0, 1]);
    let data = [
        0, 0, 0, 0, 0, 0, 0, 0, // remainder of GetMap header
        32, 32, 0, 0, 2, 1, 0, 0, // one type using Mod3, not Shift or Mod5
        1, 32, 1, 32, 0, 0, 0, 0,
        0, 0, 0, 0, 2, 2, 4, 0, // two groups, two symbols each
        97, 0, 0, 0, 98, 0, 0, 0, 99, 0, 0, 0, 100, 0, 0, 0,
    ];
    // XKB redirects to the first group if the specified group is absent.
    for (policy, expected) in [(2, b'b'), (0x42, b'd'), (0x92, b'd'), (0xb2, b'b')] {
        let mut row = data;
        row[28] = policy;
        let map = Map::read(&mut &row[..], &header).unwrap();
        assert_eq!(map.symbol(24, 0, 129), u32::from(b'a'));
        assert_eq!(map.symbol(24, 2, 33), u32::from(expected));
    }
    // More levels than the key's width, absent type, illegal group count
    // or action, inconsistent symbol count, and a missing preserve array.
    for (index, value) in [(12, 3), (18, 2), (24, 1), (25, 255), (28, 5), (28, 0xc2), (29, 3), (30, 3), (14, 1)] {
        let mut bad = data;
        bad[index] = value;
        let result = Map::read(&mut &bad[..], &header);
        assert!(matches!(result, Err(e) if e.kind() == io::ErrorKind::InvalidData), "byte {index}: {value}");
    }
    for total in [3, 5] {
        let mut bad = header;
        bad[18] = total;
        assert!(matches!(Map::read(&mut &data[..], &bad), Err(e) if e.kind() == io::ErrorKind::InvalidData));
    }
    for len in 0..data.len() {
        assert!(matches!(Map::read(&mut &data[..len], &header), Err(e) if e.kind() == io::ErrorKind::UnexpectedEof));
    }
    // Impossible sizes must fail before allocating or reading a body.
    for words in [0u32, 1, 9, 776, u32::MAX] {
        let mut bad = header;
        bad[4..8].copy_from_slice(&words.to_le_bytes());
        let mut input = &data[..];
        assert!(matches!(Map::read(&mut input, &bad), Err(e) if e.kind() == io::ErrorKind::InvalidData));
        assert_eq!(input.len(), data.len());
    }
}

#[test]
fn detectable_repeat_tracks_physical_keys_until_release_or_focus_loss() {
    struct Legacy;
    impl crate::Frames for Legacy {
        fn frame(&mut self, _: f32, _: f32, _: f32, input: &[Input], draw: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String> {
            assert_eq!(input, [Key::Down, Key::Up, Key::Down, Key::Down, Key::Down].map(Input::Key));
            draw(inuit_gpu::Source { records: &[], masks: &[], pictures: &[], marks: &[] });
            Ok(())
        }
    }
    for detectable in [false, true] {
        let mut host: Host = Host::software(Box::new(Legacy));
        let mut keyboard = Keyboard::new([8, 255], detectable);
        for (code, pressed) in [(108, true), (103, true), (108, true), (108, false), (108, true)] {
            keyboard.key(&mut host, code, pressed, 0);
        }
        keyboard.focus_out(&mut host.input);
        keyboard.key(&mut host, 108, true, 0);
        assert_eq!(host.repeats, if detectable { vec![2] } else { vec![] });
        host.draw(1.).unwrap();
        assert!(host.repeats.is_empty());
    }
}

#[test]
fn dead_keys_preserve_uncomposable_letters_and_reset_on_remap() {
    let mut keyboard = Keyboard::new([8, 8], false);
    assert_eq!(keyboard.pending.feed(0xfe51).as_deref(), Some(""));
    assert_eq!(keyboard.pending.feed(0x71).as_deref(), Some("q\u{301}"));
    keyboard.pending.feed(0xfe51);
    assert_eq!(keyboard.pending.feed(0x20).as_deref(), Some("´"));
    keyboard.pending.feed(0xfe51);
    assert!(keyboard.mapping(&mut &[][..], 2, 1).is_err());
    keyboard.mapping(&mut &[0; 8][..], 2, 2).unwrap();
    assert_eq!(keyboard.pending.feed(0x65).as_deref(), Some("é"));
    keyboard.pending.feed(0xfe51);
    keyboard.mapping(&mut &[97, 0, 0, 0, 65, 0, 0, 0][..], 2, 2).unwrap();
    assert_eq!(keyboard.pending.feed(0x65).as_deref(), Some("e"));
}
