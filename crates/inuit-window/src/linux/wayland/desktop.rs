use super::{Event, Keyboard, Pacing, Pointer, malformed, message, string};
use crate::linux::{Host, compose::Pending, host::extent, readable};
use crate::{Input, Key};
use std::collections::{HashMap, VecDeque};
use std::ffi::OsString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::{fs::FileExt, net::UnixStream};
use std::path::PathBuf;
use std::time::Instant;

mod presentation;
mod repeat;
#[cfg(test)]
mod tests;

const DISPLAY: u32 = 1;
const REGISTRY: u32 = 2;
const SYNC: u32 = 3;

struct Connection {
    socket: UnixStream,
    files: VecDeque<File>,
    globals: HashMap<String, (u32, u32)>,
    seats: VecDeque<(u32, u32)>,
    next: u32,
    recycled: Vec<u32>,
}

// Wayland sends descriptors in argument order, possibly alongside bytes of
// earlier events. Collect them on every read, including partial headers.
impl Read for Connection {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.receive(bytes, 0)
    }
}

impl Connection {
    fn receive(&mut self, bytes: &mut [u8], flags: i32) -> io::Result<usize> {
        let mut iov = libc::iovec { iov_base: bytes.as_mut_ptr().cast(), iov_len: bytes.len() };
        let mut control = [0usize; 40];
        // SAFETY: both buffers live through recvmsg. The kernel fills the aligned
        // control buffer; take ownership of every received fd even on truncation.
        unsafe {
            let mut msg: libc::msghdr = std::mem::zeroed();
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = control.as_mut_ptr().cast();
            msg.msg_controllen = size_of_val(&control);
            let n = libc::recvmsg(self.socket.as_raw_fd(), &mut msg, libc::MSG_CMSG_CLOEXEC | flags);
            if n < 0 {
                return Err(io::Error::last_os_error());
            }
            let mut header = libc::CMSG_FIRSTHDR(&msg);
            while !header.is_null() {
                if (*header).cmsg_level == libc::SOL_SOCKET && (*header).cmsg_type == libc::SCM_RIGHTS {
                    let count = ((*header).cmsg_len - libc::CMSG_LEN(0) as usize) / size_of::<i32>();
                    let fds = libc::CMSG_DATA(header).cast::<i32>();
                    for i in 0..count {
                        self.files.push_back(File::from_raw_fd(fds.add(i).read_unaligned()));
                    }
                }
                header = libc::CMSG_NXTHDR(&msg, header);
            }
            if msg.msg_flags & libc::MSG_CTRUNC != 0 || self.files.len() > 32 {
                return Err(malformed());
            }
            Ok(n as usize)
        }
    }

    fn queued_bytes(&self) -> io::Result<usize> {
        let mut bytes = 0i32;
        // SAFETY: FIONREAD writes one int, and the socket stays open.
        if unsafe { libc::ioctl(self.socket.as_raw_fd(), libc::FIONREAD, &mut bytes) } < 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(bytes.max(0) as usize)
    }

    // Read at most one message, retaining a split header or body across
    // frames. Never switch the socket's writes to nonblocking mode.
    fn event(&mut self, partial: &mut Vec<u8>, budget: &mut usize) -> io::Result<Option<Event>> {
        loop {
            let have = partial.len();
            let size = if have < 8 { 8 } else { Event::size(&partial[..8])? };
            if have >= 8 && have == size {
                let event = Event::decode(&partial[..8], &partial[8..])?;
                partial.clear();
                return Ok(Some(event));
            }
            if *budget == 0 { return Ok(None); }
            partial.resize(have + (size - have).min(*budget), 0);
            match self.receive(&mut partial[have..], libc::MSG_DONTWAIT) {
                Ok(0) => return Err(io::ErrorKind::UnexpectedEof.into()),
                Ok(n) => {
                    partial.truncate(have + n);
                    *budget -= n;
                }
                Err(e) => {
                    partial.truncate(have);
                    match e.kind() {
                        io::ErrorKind::WouldBlock => return Ok(None),
                        io::ErrorKind::Interrupted => continue,
                        _ => return Err(e),
                    }
                }
            }
        }
    }

    fn connect(display: OsString) -> io::Result<Self> {
        let mut path = PathBuf::from(display);
        if path.is_relative() {
            let dir = std::env::var_os("XDG_RUNTIME_DIR").ok_or_else(|| io::Error::other("missing XDG_RUNTIME_DIR"))?;
            path = PathBuf::from(dir).join(path);
        }
        let mut c = Self {
            socket: UnixStream::connect(path)?,
            files: VecDeque::new(),
            globals: HashMap::new(),
            seats: VecDeque::new(),
            next: 4,
            recycled: vec![],
        };
        c.send(DISPLAY, 1, &[REGISTRY])?;
        c.send(DISPLAY, 0, &[SYNC])?;
        loop {
            let e = Event::read(&mut c)?;
            match (e.id, e.op) {
                (REGISTRY, 0) => {
                    let (interface, name, version) = e.global()?;
                    if interface == "wl_seat" {
                        c.seats.push_back((name, version));
                    } else {
                        c.globals.entry(interface).or_insert((name, version));
                    }
                }
                (REGISTRY, 1) => {
                    let removed = e.arg(0)?;
                    c.seats.retain(|&(name, _)| name != removed);
                    c.globals.retain(|_, (name, _)| *name != removed);
                }
                (SYNC, 0) => return Ok(c),
                _ => {}
            }
        }
    }

    fn send(&mut self, id: u32, op: u16, args: &[u32]) -> io::Result<()> {
        self.socket.write_all(&message(id, op, args))
    }

    fn id(&mut self) -> u32 {
        self.recycled.pop().unwrap_or_else(|| {
            let id = self.next;
            self.next += 1;
            id
        })
    }

    fn bind(&mut self, interface: &str, version: u32) -> io::Result<u32> {
        let &(name, _) = self
            .globals
            .get(interface)
            .filter(|(_, v)| *v >= version)
            .ok_or_else(|| io::Error::other(format!("missing {interface} version {version}")))?;
        self.bind_named(interface, name, version)
    }

    fn bind_seat(&mut self, max_version: u32) -> io::Result<u32> {
        // One active seat. Keep other advertised seats in order for failover.
        match self.seats.front().copied() {
            Some((name, version)) => self.bind_named("wl_seat", name, version.min(max_version)),
            None => Ok(0),
        }
    }

    fn bind_named(&mut self, interface: &str, name: u32, version: u32) -> io::Result<u32> {
        let id = self.id();
        let mut args = vec![name];
        args.extend(string(interface)?);
        args.extend([version, id]);
        self.send(REGISTRY, 0, &args)?;
        Ok(id)
    }

    fn create(&mut self, parent: u32, op: u16, args: &[u32]) -> io::Result<u32> {
        let id = self.id();
        let mut words = vec![id];
        words.extend_from_slice(args);
        self.send(parent, op, &words)?;
        Ok(id)
    }
}

fn keymap(file: File, format: u32, size: u32) -> io::Result<Option<xkb::State>> {
    if format != 1 {
        return Ok(None);
    }
    if !(1..=4 * 1024 * 1024).contains(&size) {
        return Err(malformed());
    }
    let mut bytes = vec![0; size as usize];
    file.read_exact_at(&mut bytes, 0)?;
    if bytes.pop() != Some(0) {
        return Err(malformed());
    }
    let text = std::str::from_utf8(&bytes).map_err(|_| malformed())?;
    let map = text.parse().map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "invalid XKB keymap"))?;
    Ok(Some(xkb::State::new(map)))
}

impl Keyboard {
    fn symbol(&self, state: &mut xkb::State, code: u32) -> io::Result<u32> {
        state.update_mask(self.mods, 0, 0, 0, 0, self.group);
        Ok(state.key_one_sym(code.checked_add(8).ok_or_else(malformed)?).0)
    }
}

// Track delivered modifiers, not the XKB mask: AltGr can occupy the Alt key
// without sending Alt, and Caps Lock reports a toggle rather than a held key.
#[derive(Default)]
struct HeldModifiers(Vec<(u32, &'static str)>);

impl HeldModifiers {
    fn update(&mut self, code: u32, input: &mut Vec<Input>, start: usize) {
        let [Input::Key(Key::Modifier { modifier, pressed })] = &input[start..] else {
            return;
        };
        if *modifier == "caps-lock" {
            return;
        }
        let was_down = self.0.iter().any(|&(_, name)| name == *modifier);
        self.0.retain(|&(key, _)| key != code);
        if *pressed {
            self.0.push((code, modifier));
        }
        // Left and right share a single logical modifier in Input.
        if was_down == self.0.iter().any(|&(_, name)| name == *modifier) {
            input.pop();
        }
    }

    fn leave(&mut self, input: &mut Vec<Input>) {
        while let Some((_, modifier)) = self.0.pop() {
            self.0.retain(|&(_, name)| name != modifier);
            input.push(Input::Key(Key::Modifier { modifier, pressed: false }));
        }
    }
}

#[test]
fn leave_releases_each_held_modifier_once_without_toggling_caps_lock() {
    let mut held = HeldModifiers::default();
    let mut input = vec![];
    for (code, pressed) in [(58, true), (42, true), (54, true), (42, false), (29, true)] {
        let start = input.len();
        crate::linux::keys::key(&mut input, code, pressed, 0, None);
        held.update(code, &mut input, start);
    }
    let key = |modifier, pressed| Input::Key(Key::Modifier { modifier, pressed });
    assert_eq!(input, [key("caps-lock", true), key("shift", true), key("ctrl", true)]);
    input.clear();
    held.leave(&mut input);
    held.leave(&mut input);
    assert_eq!(input, [key("ctrl", false), key("shift", false)]);
}

struct Buffer {
    file: File,
    id: u32,
    size: (u32, u32),
    // Bounds missed since this file was last written, even while busy.
    repair: [u32; 4],
}

impl Buffer {
    fn new(c: &mut Connection, shm: u32, (w, h): (u32, u32)) -> io::Result<Self> {
        // SAFETY: the name is terminated; ownership of a successful result passes to File.
        let fd = unsafe { libc::memfd_create(c"inuit".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(io::Error::last_os_error());
        }
        let file = unsafe { File::from_raw_fd(fd) };
        let bytes = w * h * 4;
        file.set_len(bytes.into())?;
        let pool = c.id();
        let mut request = message(shm, 0, &[pool, bytes]);
        let mut iov = libc::iovec { iov_base: request.as_mut_ptr().cast(), iov_len: request.len() };
        let mut control = [0usize; 8];
        // SAFETY: control is word aligned and holds one SCM_RIGHTS descriptor.
        // All storage and both descriptors stay live through sendmsg.
        let n = unsafe {
            let mut msg: libc::msghdr = std::mem::zeroed();
            msg.msg_iov = &mut iov;
            msg.msg_iovlen = 1;
            msg.msg_control = control.as_mut_ptr().cast();
            msg.msg_controllen = libc::CMSG_SPACE(size_of::<i32>() as u32) as usize;
            let header = libc::CMSG_FIRSTHDR(&msg);
            (*header).cmsg_level = libc::SOL_SOCKET;
            (*header).cmsg_type = libc::SCM_RIGHTS;
            (*header).cmsg_len = libc::CMSG_LEN(size_of::<i32>() as u32) as usize;
            libc::CMSG_DATA(header).cast::<i32>().write_unaligned(fd);
            libc::sendmsg(c.socket.as_raw_fd(), &msg, libc::MSG_NOSIGNAL)
        };
        if n < 0 {
            return Err(io::Error::last_os_error());
        }
        if n == 0 {
            return Err(io::ErrorKind::WriteZero.into());
        }
        c.socket.write_all(&request[n as usize..])?;
        let id = c.create(pool, 0, &[0, w, h, w * 4, 1])?; // WL_SHM_FORMAT_XRGB8888
        c.send(pool, 1, &[])?; // the buffer retains its pool
        Ok(Self { file, id, size: (w, h), repair: [0, 0, w, h] })
    }

    fn invalidate(&mut self, damage: [u32; 4]) {
        if self.repair == [0; 4] {
            self.repair = damage;
        } else if damage != [0; 4] {
            let [l, t, r, b] = self.repair;
            self.repair = [l.min(damage[0]), t.min(damage[1]), r.max(damage[2]), b.max(damage[3])];
        }
    }

    fn update(&mut self, pixels: &[u8]) -> io::Result<()> {
        let [l, t, r, b] = self.repair.map(|n| n as usize);
        let width = self.size.0 as usize;
        // A wide band costs less as one write than a syscall per scanline.
        if r - l > width / 2 {
            let start = t * width * 4;
            self.file.write_all_at(&pixels[start..b * width * 4], start as u64)?;
        } else {
            for y in t..b {
                let start = (y * width + l) * 4;
                self.file.write_all_at(&pixels[start..(y * width + r) * 4], start as u64)?;
            }
        }
        self.repair = [0; 4];
        Ok(())
    }
}

pub(in crate::linux) fn run<F: crate::linux::host::WindowFrames + ?Sized>(host: Host<F>, display: OsString) -> io::Result<()> {
    run_connected(host, Connection::connect(display)?)
}

fn run_connected<F: crate::linux::host::WindowFrames + ?Sized>(mut host: Host<F>, mut c: Connection) -> io::Result<()> {
    let compositor = c.bind("wl_compositor", 4)?;
    let shm = c.bind("wl_shm", 1)?;
    let wm = c.bind("xdg_wm_base", 1)?;
    let surface = c.create(compositor, 0, &[])?;
    let xdg = c.create(wm, 2, &[surface])?;
    let top = c.create(xdg, 1, &[])?;
    c.send(top, 2, &string(&host.title)?)?;
    let (viewport, fractional) =
        if c.globals.contains_key("wp_viewporter") && c.globals.contains_key("wp_fractional_scale_manager_v1") {
            let viewporter = c.bind("wp_viewporter", 1)?;
            let manager = c.bind("wp_fractional_scale_manager_v1", 1)?;
            (c.create(viewporter, 1, &[surface])?, c.create(manager, 1, &[surface])?)
        } else {
            (0, 0)
        };
    let metadata = host.frames.linux_scroll_metadata();
    let seat_version = if metadata { 8 } else { 5 }; // axis_value120 since v8
    let mut seat = c.bind_seat(seat_version)?;
    let mut stderr = io::stderr();
    let mut trace = std::env::var_os("INUIT_TRACE_PRESENTATION")
        .map(|_| presentation::Trace::bind(&mut c, &mut stderr)).transpose()?;
    c.send(surface, 6, &[])?; // initial empty commit

    let mut slots: [Option<Buffer>; 2] = [None, None];
    let mut pace = Pacing::default();
    let mut pointer = Pointer { metadata, ..Pointer::default() };
    let mut keys = Keyboard::default();
    let mut held = HeldModifiers::default();
    let mut repeat = repeat::Repeat::default();
    let mut layout: Option<xkb::State> = None;
    let mut compose = Pending::default();
    let (mut mouse, mut keyboard) = (0, 0);
    let mut pending = None;
    let mut configured = false;
    let mut reconfigure = false;
    let mut scale = 1.;
    let mut press_pending = false;
    let mut partial = Vec::new();
    let mut batch = None;
    loop {
        // A released slot may never be selected again, especially while
        // callbacks are suspended. Retire obsolete sizes independently of drawing.
        for (slot, busy) in slots.iter_mut().zip(pace.busy) {
            if busy.is_none() && let Some(buffer) = slot && buffer.size != extent(host.size, scale)? {
                c.send(buffer.id, 0, &[])?;
                *slot = None;
            }
        }
        let available = if configured { pace.available(reconfigure) } else { None };
        // Draw the original press before repeating it. Pointer input can
        // share a frame with a repeat, even on a continuously moving mouse.
        let deadline = if available.is_some() && !press_pending { repeat.deadline() } else { None };
        let due = deadline.is_some_and(|at| at <= Instant::now());
        // A callback can precede a tap on the previous picture. Snapshot
        // once: new motion cannot extend this animation or repeat batch.
        // Input alone still triggers a draw without draining the socket.
        if batch.is_none() && (due || (available.is_some() && !reconfigure && host.frames.needs_frame())) {
            batch = Some(c.queued_bytes()?);
        }
        let mut event = None;
        if let Some(bytes) = &mut batch {
            event = c.event(&mut partial, bytes)?;
            if event.is_none() { batch = None; }
        }
        if due && event.is_none() && let Some(code) = repeat.due(Instant::now()) && let Some(state) = &mut layout {
            if host.capturing_key() {
                repeat.cancel();
            } else {
                let start = host.input.len();
                compose.key(&mut host, code, true, keys.mods, keys.symbol(state, code)?);
                host.repeats.extend(start..host.input.len());
            }
        }
        if event.is_none() && let Some(free) = available && (reconfigure || host.needs_frame()) {
            let size = extent(host.size, scale)?;
            let index = slots.iter().zip(pace.busy)
                .position(|(slot, busy)| slot.is_some() && busy.is_none())
                .unwrap_or(free);
            let slot = &mut slots[index];
            if slot.is_none() {
                *slot = Some(Buffer::new(&mut c, shm, size)?);
            }
            super::pointer_pixels(&mut host.input, scale);
            let (pixels, damage) = host.draw(scale)?;
            press_pending = false;
            for buffer in slots.iter_mut().flatten() {
                if buffer.size == size {
                    buffer.invalidate(damage);
                }
            }
            let buffer = slots[index].as_mut().unwrap();
            buffer.update(pixels)?;
            if viewport != 0 {
                c.send(viewport, 2, &[host.size.0, host.size.1])?;
            }
            c.send(surface, 1, &[buffer.id, 0, 0])?;
            // The surface is relative to the last commit, not this slot.
            let [l, t, r, b] = damage;
            if damage != [0; 4] {
                c.send(surface, 9, &[l, t, r - l, b - t])?;
            }
            if pace.callback.is_none() {
                pace.callback = Some(c.create(surface, 3, &[])?);
            }
            pace.busy[index] = Some(buffer.id);
            if let Some(trace) = &mut trace {
                trace.commit(&mut c, surface, index, buffer)?;
            } else {
                c.send(surface, 6, &[])?;
            }
            reconfigure = false;
            continue;
        }
        if event.is_none() && readable(&c.socket, deadline)? {
            let mut unlimited = usize::MAX;
            event = c.event(&mut partial, &mut unlimited)?;
        }
        let Some(e) = event else { continue };
        if let Some(trace) = &mut trace {
            trace.observe(&mut c, &e)?;
        }
        match (e.id, e.op) {
            (DISPLAY, 1) => c.recycled.push(e.arg(0)?),
            (id, 0) if id == wm => c.send(wm, 3, &[e.arg(0)?])?,
            (id, 1) if id == top => return Ok(()),
            (id, 0) if id == top => {
                pending = Some(e.configured_size(host.size)?);
            }
            (id, 0) if id == xdg => {
                c.send(xdg, 4, &[e.arg(0)?])?;
                if let Some(size) = pending.take() {
                    host.size = size;
                }
                configured = true;
                reconfigure = true;
            }
            (id, 0) if id == fractional => {
                scale = e.arg(0)? as f32 / 120.;
                reconfigure = true;
            }
            (REGISTRY, 0) => {
                let (interface, name, version) = e.global()?;
                if interface == "wl_seat" {
                    c.seats.push_back((name, version));
                    if seat == 0 {
                        seat = c.bind_seat(seat_version)?;
                    }
                }
            }
            (id, op) if (id, op) == (REGISTRY, 1) || (id, op) == (seat, 0) => {
                // A seat can disappear without a final capabilities or leave event.
                let removed = e.id == REGISTRY;
                let value = e.arg(0)?;
                let Some(&(name, version)) = c.seats.front() else { continue };
                if removed && value != name {
                    c.seats.retain(|&(id, _)| id != value);
                    continue;
                }
                let caps = if removed { 0 } else { value };
                if caps & 1 != 0 && mouse == 0 {
                    mouse = c.create(seat, 0, &[])?;
                    pointer.framed = version >= 5;
                } else if caps & 1 == 0 && mouse != 0 {
                    // A disconnected mouse need not send leave or button-up.
                    host.input.extend(pointer.leave());
                    if version >= 3 {
                        c.send(mouse, 1, &[])?; // wl_pointer.release
                        mouse = 0;
                    }
                }
                if caps & 2 != 0 && keyboard == 0 {
                    keyboard = c.create(seat, 1, &[])?;
                } else if caps & 2 == 0 && keyboard != 0 {
                    if version >= 3 {
                        c.send(keyboard, 0, &[])?; // wl_keyboard.release
                    }
                    if removed || version >= 3 {
                        keyboard = 0;
                        layout = None;
                    }
                    repeat = repeat::Repeat::default();
                    if keys.focused { host.cancel_keys(); }
                    held.leave(&mut host.input);
                    keys = Keyboard::default();
                    compose.reset();
                }
                if removed {
                    if version >= 5 {
                        c.send(seat, 3, &[])?; // wl_seat.release
                    }
                    mouse = 0;
                    c.seats.pop_front();
                    seat = c.bind_seat(seat_version)?;
                }
            }
            (id, _) if id == mouse => {
                let scroll = (metadata && e.op == 5).then(|| pointer.scroll.vertical());
                if let Some(input) = pointer.event(&e, surface)? {
                    if let Some((lines, continuous)) = scroll {
                        host.frames.linux_scroll(host.input.len(), lines, continuous);
                    }
                    host.input.push(input);
                }
            }
            (id, 0) if id == keyboard => {
                let file = c.files.pop_front().ok_or_else(malformed)?;
                layout = keymap(file, e.arg(0)?, e.arg(1)?)?;
                if keys.focused { host.cancel_keys(); }
                repeat.cancel();
                compose.reset();
            }
            (id, 5) if id == keyboard => {
                repeat.configure(e.arg(0)? as i32, e.arg(1)? as i32, Instant::now());
            }
            (id, _) if id == keyboard => {
                let group = keys.group;
                let focused = keys.focused;
                if let Some((code, pressed, mods)) = keys.event(&e, surface)? {
                    let start = host.input.len();
                    let sym = match &mut layout {
                        Some(state) => keys.symbol(state, code)?,
                        None => 0,
                    };
                    host.physical_key(code, pressed, mods, sym, &compose);
                    if let Some(state) = &mut layout {
                        let capturing = host.capturing_key();
                        compose.key(&mut host, code, pressed, mods, sym);
                        if !pressed {
                            repeat.release(code);
                        } else if state.key_repeats(code + 8) {
                            match host.input.get(start) {
                                Some(Input::Key(Key::Modifier { .. })) => {}
                                Some(_) if !capturing => {
                                    repeat.press(code, Instant::now());
                                    press_pending = true;
                                }
                                _ => repeat.cancel(),
                            }
                        }
                    } else {
                        host.key(code, pressed, mods);
                    }
                    held.update(code, &mut host.input, start);
                } else if focused && !keys.focused {
                    host.cancel_keys();
                    repeat.cancel();
                    held.leave(&mut host.input);
                    compose.reset();
                } else if group != keys.group {
                    host.cancel_keys();
                    repeat.cancel();
                    compose.reset();
                }
            }
            // Of the interfaces we bind, only wl_keyboard.keymap has opcode
            // zero and two words (format, size). Drain its file even after
            // unplug: v1/v2 keyboards have no release or matching delete_id.
            (_, 0) if e.words.len() == 2 => {
                c.files.pop_front().ok_or_else(malformed)?;
            }
            (id, 0) => pace.done(id),
            _ => {}
        }
    }
}

#[test]
fn active_group_and_shift_select_the_symbol_on_the_same_key() {
    let map = r#"xkb_keymap {
        xkb_keycodes { <AD01> = 24; };
        xkb_types { type "TWO_LEVEL" { modifiers = Shift; map[Shift] = Level2; }; };
        xkb_compatibility { };
        xkb_symbols { key <AD01> {
            type = "TWO_LEVEL", symbols[Group1] = [ q, Q ], symbols[Group2] = [ a, A ]
        }; };
    };"#;
    let mut state = xkb::State::new(map.parse().unwrap());
    let mut keys = Keyboard { focused: true, ..Keyboard::default() };
    for (group, shift, expected) in [(0, 0, 'q'), (1, 0, 'a'), (1, 1, 'A'), (0, 1, 'Q')] {
        let event = Event::read(&mut &message(8, 4, &[1, 0, shift, 0, group])[..]).unwrap();
        keys.event(&event, 7).unwrap();
        assert_eq!(keys.symbol(&mut state, 16).unwrap(), expected as u32);
    }
}
