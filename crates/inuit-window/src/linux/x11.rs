//! Core X11, little-endian requests and a depth-24 ZPixmap. The connection
//! owns all server resources; closing it also destroys the window and GC.

use crate::Input;
use std::io::{self, Read, Write};

#[cfg(target_os = "linux")]
mod keyboard;

fn invalid(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn display(value: &str) -> io::Result<(u16, u8)> {
    let bad = || invalid("expected local DISPLAY :number[.screen]");
    let local = value.strip_prefix("unix").unwrap_or(value);
    let local = local.strip_prefix(':').ok_or_else(bad)?;
    let (number, screen) = local.split_once('.').unwrap_or((local, "0"));
    Ok((number.parse().map_err(|_| bad())?, screen.parse().map_err(|_| bad())?))
}

fn take<'a>(bytes: &mut &'a [u8], len: usize) -> io::Result<&'a [u8]> {
    let (field, rest) = bytes.split_at_checked(len).ok_or_else(|| invalid("truncated X11 record"))?;
    *bytes = rest;
    Ok(field)
}

const MAGIC: &[u8] = b"MIT-MAGIC-COOKIE-1";

// Xauthority uses big-endian lengths, independent of the X connection.
fn cookie<'a>(mut data: &'a [u8], host: &[u8], number: &[u8]) -> io::Result<Option<&'a [u8]>> {
    fn short(bytes: &mut &[u8]) -> io::Result<u16> {
        let n = take(bytes, 2)?;
        Ok(u16::from_be_bytes([n[0], n[1]]))
    }
    fn field<'a>(bytes: &mut &'a [u8]) -> io::Result<&'a [u8]> {
        let len = short(bytes)?;
        take(bytes, len as usize)
    }
    while !data.is_empty() {
        let family = short(&mut data)?;
        let address = field(&mut data)?;
        let display = field(&mut data)?;
        let name = field(&mut data)?;
        let key = field(&mut data)?;
        if (family == 65535 || (family == 256 && address == host))
            && (display.is_empty() || display == number)
            && name == MAGIC
            && key.len() == 16
        {
            return Ok(Some(key));
        }
    }
    Ok(None)
}

fn hello(out: &mut impl Write, auth: Option<&[u8]>) -> io::Result<()> {
    let mut request = [b'l', 0, 11, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    if let Some(key) = auth {
        request[6] = MAGIC.len() as u8;
        request[8] = key.len() as u8;
        out.write_all(&request)?;
        out.write_all(MAGIC)?;
        out.write_all(&[0, 0])?;
        out.write_all(key)
    } else {
        out.write_all(&request)
    }
}

// Offsets below are relative to fixed-size records obtained with take or read_exact.
fn half(data: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes([data[offset], data[offset + 1]])
}

fn word(data: &[u8], offset: usize) -> u32 {
    u32::from(half(data, offset)) | (u32::from(half(data, offset + 2)) << 16)
}

#[derive(Debug, PartialEq)]
struct Setup {
    root: u32,
    window: u32,
    gc: u32,
    limit: u16, // four-byte units, including the request header
    keys: [u8; 2],
}

fn setup(input: &mut impl Read, screen: u8) -> io::Result<Setup> {
    let mut header = [0; 8];
    input.read_exact(&mut header)?;
    let mut body = vec![0; usize::from(half(&header, 6)) * 4];
    input.read_exact(&mut body)?;
    if header[0] != 1 {
        return Err(io::Error::new(io::ErrorKind::PermissionDenied, "X11 setup refused; check XAUTHORITY"));
    }
    let mut bytes = body.as_slice();
    let info = take(&mut bytes, 32)?;
    let base = word(info, 4);
    let mask = word(info, 8);
    let limit = half(info, 18);
    if mask.count_ones() < 2 || base & mask != 0 || limit < 9 || screen >= info[20] {
        return Err(invalid("invalid X11 resource IDs, request limit or screen"));
    }
    let first = mask & mask.wrapping_neg();
    let second = (mask ^ first) & (mask ^ first).wrapping_neg();
    let vendor = half(info, 16) as usize;
    take(&mut bytes, vendor.next_multiple_of(4))?;
    let formats = take(&mut bytes, 8 * usize::from(info[21]))?;
    if info[22] != 0 || !formats.chunks_exact(8).any(|f| f[..3] == [24, 32, 32]) {
        return Err(invalid("X11 needs little-endian 24/32 BGRX pixmaps with 32-bit scanlines"));
    }
    for index in 0..=screen {
        let root = take(&mut bytes, 40)?;
        let mut compatible = false;
        for _ in 0..root[39] {
            let depth = take(&mut bytes, 8)?;
            let visuals = take(&mut bytes, 24 * usize::from(half(depth, 2)))?;
            compatible |= depth[0] == 24
                && visuals.chunks_exact(24).any(|v| {
                    word(v, 0) == word(root, 32)
                        && v[4] == 4
                        && word(v, 8) == 0xff0000
                        && word(v, 12) == 0xff00
                        && word(v, 16) == 0xff
                });
        }
        if index == screen && root[38] == 24 && compatible {
            let keys = [info[26], info[27]];
            if keys[0] < 8 || keys[0] > keys[1] {
                return Err(invalid("invalid X11 keycode range"));
            }
            return Ok(Setup { root: word(root, 0), window: base | first, gc: base | second, limit, keys });
        }
    }
    Err(invalid("X11 needs a depth-24 TrueColor BGRX root visual"))
}

fn packet(input: &mut impl Read) -> io::Result<[u8; 32]> {
    let mut bytes = [0; 32];
    input.read_exact(&mut bytes)?;
    if bytes[0] == 0 {
        return Err(io::Error::other(format!(
            "X11 error {} on request {} (sequence {})",
            bytes[1],
            bytes[10],
            half(&bytes, 2)
        )));
    }
    Ok(bytes)
}

fn dimensions((w, h): (u32, u32)) -> io::Result<u32> {
    // PutImage destinations are signed 16-bit coordinates.
    if !(1..=32767).contains(&w) || !(1..=32767).contains(&h) {
        return Err(invalid("X11 dimensions outside 1..32767"));
    }
    Ok(w | h << 16)
}

#[derive(Debug, PartialEq)]
struct Close {
    window: u32,
    protocols: u32,
    delete: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Xkb {
    opcode: u8,
    event: u8,
    detectable_repeat: bool,
}

impl Setup {
    fn keyboard_mapping(&self, out: &mut impl Write, xkb: Option<Xkb>) -> io::Result<()> {
        if let Some(xkb) = xkb {
            // XkbGetMap: core keyboard, all key types and symbols.
            let mut request = [0; 28];
            request[..8].copy_from_slice(&[xkb.opcode, 8, 7, 0, 0, 1, 3, 0]);
            out.write_all(&request)?;
        } else {
            let [first, last] = self.keys;
            self.request(out, 101, &[], &[first, last - first + 1])?;
        }
        out.flush()
    }

    fn request(&self, out: &mut impl Write, opcode: u8, words: &[u32], data: &[u8]) -> io::Result<()> {
        let units = 1 + words.len() + data.len().div_ceil(4);
        if units > usize::from(self.limit) {
            return Err(invalid("X11 request exceeds server limit"));
        }
        out.write_all(&[opcode, 0, units as u8, (units >> 8) as u8])?;
        for word in words {
            out.write_all(&word.to_le_bytes())?;
        }
        out.write_all(data)?;
        out.write_all(&[0; 3][..data.len().next_multiple_of(4) - data.len()])
    }

    fn open(&self, input: &mut impl Read, out: &mut impl Write, size: (u32, u32), title: &str, origin: bool) -> io::Result<(Close, Option<Xkb>)> {
        let dims = dimensions(size)?;
        // Only fixed-size replies before selecting window events.
        let mut response = || {
            loop {
                let reply = packet(input)?;
                if reply[0] == 1 && word(&reply, 4) == 0 {
                    return Ok(reply);
                }
                if reply[0] != 34 {
                    // MappingNotify may arrive unsolicited.
                    return Err(invalid("unexpected X11 setup reply"));
                }
            }
        };
        let mut query = |opcode, arg, data: &[u8]| {
            self.request(out, opcode, &[arg], data)?;
            out.flush()?;
            response()
        };
        let mut atom = |name: &str| query(16, name.len() as u32, name.as_bytes()).map(|r| word(&r, 8));
        let window = self.window;
        let protocols = atom("WM_PROTOCOLS")?;
        let delete = atom("WM_DELETE_WINDOW")?;
        let net_name = atom("_NET_WM_NAME")?;
        let utf8 = atom("UTF8_STRING")?;
        // XKB-aware clients receive the effective group in core key events.
        let extension = query(98, 9, b"XKEYBOARD")?;
        let xkb = if extension[8] != 0 && query(extension[9], 1, &[])?[1] != 0 {
            // XkbPerClientFlags: ask for detectable repeat so only physical
            // releases end a held Compose prefix. Older servers may decline.
            let mut flags = [0; 28];
            flags[..13].copy_from_slice(&[extension[9], 21, 7, 0, 0, 1, 0, 0, 1, 0, 0, 0, 1]);
            out.write_all(&flags)?;
            out.flush()?;
            let reply = response()?;
            let detectable_repeat = word(&reply, 8) & word(&reply, 12) & 1 != 0;
            // XkbUseExtension 1.0 replaces core map notifications. Select
            // NewKeyboardNotify and MapNotify on the core keyboard (0x100).
            out.write_all(&[extension[9], 1, 4, 0, 0, 1, 3, 0, 0, 0, 3, 0, 255, 0, 255, 0])?;
            Some(Xkb { opcode: extension[9], event: extension[10], detectable_repeat })
        } else {
            None
        };
        // Key, button, crossing, pointer motion, Exposure, StructureNotify and FocusChange.
        // KeymapState sends a snapshot after FocusIn and EnterNotify. A
        // still-held key must not arm another activation on its next repeat.
        let events = 0x7f | (1 << 15) | (1 << 17) | (1 << 21) | (u32::from(origin) << 14);
        self.request(out, 1, &[window, self.root, 0, dims, 1 << 16, 0, 1 << 11, events], &[])?;
        self.request(out, 55, &[self.gc, window, 0], &[])?;
        // ChangeProperty, Replace: ICCCM close protocol and legacy/UTF-8 titles.
        self.request(out, 18, &[window, protocols, 4, 32, 1], &delete.to_le_bytes())?;
        let legacy: Vec<u8> = title.chars().map(|c| u8::try_from(c).unwrap_or(b'?')).collect();
        self.request(out, 18, &[window, 39, 31, 8, legacy.len() as u32], &legacy)?;
        self.request(out, 18, &[window, net_name, utf8, 8, title.len() as u32], title.as_bytes())?;
        self.keyboard_mapping(out, xkb)?;
        self.request(out, 8, &[window], &[])?;
        out.flush()?;
        Ok((Close { window, protocols, delete }, xkb))
    }

    fn present(&self, out: &mut impl Write, size: (u32, u32), pixels: &[u8], region: [u32; 4]) -> io::Result<()> {
        dimensions(size)?;
        let (width, height) = (size.0 as usize, size.1 as usize);
        if pixels.len() != width * height * 4 {
            return Err(invalid("wrong X11 BGRX frame size"));
        }
        let [left, top, right, bottom] = region.map(|v| v as usize);
        if left >= right || top >= bottom || right > width || bottom > height {
            return Err(invalid("invalid X11 upload bounds"));
        }
        let capacity = usize::from(self.limit) - 6;
        // On Xvfb, packing strided rows broke even with sending whole rows
        // near half width. Keep exact bounds when no request packs two rows.
        let span = right - left;
        let (left, right) = if span * 2 > width && bottom - top > 1 && span * 2 <= capacity {
            (0, width)
        } else {
            (left, right)
        };
        let cols = (right - left).min(capacity);
        let rows = capacity / cols;
        for y in (top..bottom).step_by(rows) {
            for x in (left..right).step_by(cols) {
                let w = cols.min(right - x);
                let h = rows.min(bottom - y);
                let offset = 4 * (y * width + x);
                let header = [
                    72 | 2 << 8 | ((6 + w * h) as u32) << 16,
                    self.window,
                    self.gc,
                    (w | h << 16) as u32,
                    (x | y << 16) as u32,
                    24 << 8,
                ];
                out.write_all(header.map(u32::to_le_bytes).as_flattened())?;
                if w == width || h == 1 {
                    out.write_all(&pixels[offset..offset + 4 * w * h])?;
                } else {
                    // Pack the request directly into the socket's BufWriter.
                    for row in pixels[offset..].chunks(width * 4).take(h) {
                        out.write_all(&row[..w * 4])?;
                    }
                }
            }
        }
        out.flush()
    }
}

#[derive(Debug, PartialEq)]
enum Event {
    Input(Input),
    Key(u32, bool, u32),
    Keymap([u8; 32]),
    FocusOut { temporary: bool },
    MappingChanged,
    Mapping([u8; 32]),
    Resize(u32, u32),
    Expose,
    Close,
    Ignore,
}

fn event(bytes: &[u8; 32], close: &Close) -> Event {
    let kind = bytes[0] & 0x7f; // SendEvent sets the high bit, including for WM_DELETE_WINDOW.
    let detail = bytes[1];
    let state = u32::from(half(bytes, 28));
    let x = half(bytes, 24) as i16 as f32;
    let y = half(bytes, 26) as i16 as f32;
    match kind {
        1 if bytes[0] == 1 => Event::Mapping(*bytes),
        2 | 3 if detail >= 8 => Event::Key(u32::from(detail - 8), kind == 2, state),
        4 if detail == 1 => Event::Input(Input::PressDown(x, y)),
        5 if detail == 1 => Event::Input(Input::PressUp(x, y)),
        4 if (4..=7).contains(&detail) => {
            let delta = if detail == 4 || detail == 6 { -16.0 } else { 16.0 };
            let (dx, dy) = if detail < 6 { (0.0, delta) } else { (delta, 0.0) };
            Event::Input(Input::Scroll { x, y, dx, dy })
        }
        6 if state & 256 != 0 => Event::Input(Input::Drag(x, y)),
        6 | 7 => Event::Input(Input::Hover(Some((x, y)))),
        8 => Event::Input(Input::Hover(None)),
        // NotifyGrab and NotifyUngrab redirect keys without changing the
        // actual focus. NotifyWhileGrabbed is a real focus change.
        10 if word(bytes, 4) == close.window => Event::FocusOut { temporary: matches!(bytes[8], 1 | 2) },
        11 => Event::Keymap(*bytes),
        34 if bytes[4] == 1 => Event::MappingChanged,
        12 if half(bytes, 16) == 0 => Event::Expose,
        17 if word(bytes, 8) == close.window => Event::Close,
        22 if word(bytes, 8) == close.window => Event::Resize(half(bytes, 20).into(), half(bytes, 22).into()),
        33 if detail == 32
            && word(bytes, 4) == close.window
            && word(bytes, 8) == close.protocols
            && word(bytes, 12) == close.delete =>
        {
            Event::Close
        }
        _ => Event::Ignore,
    }
}

#[cfg(target_os = "linux")]
fn authority(number: u16) -> io::Result<Option<Vec<u8>>> {
    use std::{env, fs, path::PathBuf};
    let data = if let Some(path) = env::var_os("XAUTHORITY") {
        fs::read(path)?
    } else if let Some(home) = env::var_os("HOME") {
        match fs::read(PathBuf::from(home).join(".Xauthority")) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
            result => result?,
        }
    } else {
        return Ok(None);
    };
    let hostname = match env::var_os("XAUTHLOCALHOSTNAME") {
        Some(name) => name.as_encoded_bytes().to_vec(),
        None => fs::read("/proc/sys/kernel/hostname")?,
    };
    Ok(cookie(&data, hostname.trim_ascii_end(), number.to_string().as_bytes())?.map(<[u8]>::to_vec))
}

#[cfg(target_os = "linux")]
pub(super) fn run<F: super::host::WindowFrames + ?Sized>(mut host: super::Host<F>) -> io::Result<()> {
    use std::os::{
        linux::net::SocketAddrExt,
        unix::net::{SocketAddr, UnixStream},
    };
    let value = std::env::var("DISPLAY").map_err(|_| invalid("missing X11 DISPLAY"))?;
    let (number, screen) = display(&value)?;
    let path = format!("/tmp/.X11-unix/X{number}");
    let socket = UnixStream::connect(&path)
        .or_else(|_| UnixStream::connect_addr(&SocketAddr::from_abstract_name(path.as_bytes())?))?;
    let mut input = io::BufReader::new(&socket);
    let mut out = io::BufWriter::new(&socket);
    hello(&mut out, authority(number)?.as_deref())?;
    out.flush()?;
    let server = setup(&mut input, screen)?;
    let (close, xkb) = server.open(&mut input, &mut out, host.size, &host.title, F::ORIGIN)?;
    let mut keyboard = keyboard::Keyboard::new(server.keys, xkb.is_some_and(|x| x.detectable_repeat));
    let mut pointer_down = false;
    // Open requests the first map. Keep events behind each mapping change in
    // wire order, including focus loss and pointer input interleaved with keys.
    let mut waiting_for_map = true;
    let mut deferred = std::collections::VecDeque::new();
    let mut trace = std::env::var_os("INUIT_TRACE_PRESENTATION").map(|_| 0u64);
    let mut dirty = true;
    loop {
        if dirty || host.needs_frame() {
            let size = host.size;
            let (pixels, damage) = host.draw(1.0)?;
            // Expose and resize invalidate the server copy, not our pixels.
            let region = if dirty { [0, 0, size.0, size.1] } else { damage };
            if region != [0; 4] {
                server.present(&mut out, size, pixels, region)?;
            }
            if region != [0; 4] && let Some(frame) = &mut trace {
                *frame += 1;
                // A successful flush establishes both local facts. PutImage
                // copies the bytes and has no server reply or display event.
                let ns = super::monotonic_ns();
                let (w, h) = size;
                let _ = writeln!(io::stderr(), "x11 frame={frame} submitted size={w}x{h} monotonic_ns={ns}\n\
                    x11 frame={frame} released storage=client_copy monotonic_ns={ns}\n\
                    x11 frame={frame} unknown reason=put_image");
            }
            dirty = false;
        }
        // Drain one buffered batch, without starving frames during motion.
        for index in 0..256 {
            let next = if !waiting_for_map && let Some(queued) = deferred.pop_front() {
                queued
            } else {
                if input.buffer().is_empty() {
                    if index != 0 {
                        break;
                    }
                    // A settled event-driven client can wait in packet below.
                    if !host.x11_can_block() && !super::readable(&socket, None)? {
                        break;
                    }
                }
                let bytes = packet(&mut input)?;
                if xkb.is_some_and(|xkb| bytes[0] == xkb.event && bytes[1] <= 1) {
                    Event::MappingChanged
                } else {
                    event(&bytes, &close)
                }
            };
            match next {
                Event::Mapping(header) => {
                    let changed = if xkb.is_some() {
                        keyboard.xkb_mapping(&mut input, &header)?
                    } else {
                        keyboard.mapping(&mut input, header[1], word(&header, 4))?
                    };
                    if changed { host.cancel_keys(); }
                    waiting_for_map = false;
                }
                _ if waiting_for_map => deferred.push_back(next),
                Event::Close => return Ok(()),
                Event::Expose => dirty = true,
                Event::Resize(w, h) if host.size != (w, h) => {
                    dimensions((w, h))?;
                    host.size = (w, h);
                    dirty = true;
                }
                Event::Input(action) => {
                    match action {
                        Input::PressDown(..) => pointer_down = true,
                        Input::Drag(..) | Input::PressUp(..) if !pointer_down => continue,
                        Input::PressUp(..) => pointer_down = false,
                        Input::Scroll { dy, .. } if dy != 0. && host.frames.linux_scroll_metadata() => {
                            // Each core button press is exactly one detent.
                            host.frames.linux_scroll(host.input.len(), Some(dy.signum()), false);
                        }
                        _ => {}
                    }
                    host.input.push(action);
                }
                Event::Key(code, pressed, state) => keyboard.key(&mut host, code, pressed, state),
                Event::Keymap(bits) if F::ORIGIN => keyboard.keymap(&bits),
                Event::FocusOut { temporary } => {
                    host.cancel_keys();
                    keyboard.focus_out(&mut host.input);
                    // X11's implicit pointer grab can outlive keyboard focus.
                    if pointer_down && !temporary {
                        pointer_down = false;
                        host.input.push(Input::Hover(None));
                    }
                }
                Event::MappingChanged => {
                    server.keyboard_mapping(&mut out, xkb)?;
                    waiting_for_map = true;
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests;
