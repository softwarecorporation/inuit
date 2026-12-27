//! Native-endian Wayland messages. File descriptors travel outside the byte stream.
use crate::Input;
use std::io::{self, Read};

#[cfg(target_os = "linux")]
mod desktop;
#[cfg(target_os = "linux")]
pub(super) use desktop::run;

fn malformed() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, "invalid Wayland message")
}

fn message(id: u32, opcode: u16, words: &[u32]) -> Vec<u8> {
    let header = ((8 + 4 * words.len()) as u32) << 16 | u32::from(opcode);
    [id, header].iter().chain(words).flat_map(|w| w.to_ne_bytes()).collect()
}

fn string(value: &str) -> io::Result<Vec<u32>> {
    if value.len() > 4000 || value.contains('\0') {
        return Err(malformed());
    }
    let mut words = vec![value.len() as u32 + 1];
    let mut bytes = value.as_bytes().to_vec();
    bytes.resize((bytes.len() + 1).next_multiple_of(4), 0);
    words.extend(bytes.chunks_exact(4).map(|b| u32::from_ne_bytes(b.try_into().unwrap())));
    Ok(words)
}

struct Event {
    id: u32,
    op: u16,
    words: Vec<u32>,
}

impl Event {
    fn size(header: &[u8]) -> io::Result<usize> {
        let id = u32::from_ne_bytes(header[..4].try_into().unwrap());
        let packed = u32::from_ne_bytes(header[4..].try_into().unwrap());
        let size = (packed >> 16) as usize;
        if id == 0 || size < 8 || size % 4 != 0 {
            return Err(malformed());
        }
        Ok(size)
    }

    fn read(stream: &mut impl Read) -> io::Result<Self> {
        let mut header = [0; 8];
        stream.read_exact(&mut header)?;
        let mut body = vec![0; Self::size(&header)? - 8];
        stream.read_exact(&mut body)?;
        Self::decode(&header, &body)
    }

    fn decode(header: &[u8], body: &[u8]) -> io::Result<Self> {
        let id = u32::from_ne_bytes(header[..4].try_into().unwrap());
        let packed = u32::from_ne_bytes(header[4..].try_into().unwrap());
        let words = body.chunks_exact(4).map(|b| u32::from_ne_bytes(b.try_into().unwrap())).collect();
        let event = Self { id, op: packed as u16, words };
        if id == 1 && event.op == 0 {
            return Err(io::Error::other(format!(
                "object {} error {}: {}",
                event.arg(0)?,
                event.arg(1)?,
                event.text(2)?
            )));
        }
        Ok(event)
    }

    fn arg(&self, i: usize) -> io::Result<u32> {
        self.words.get(i).copied().ok_or_else(malformed)
    }

    fn text(&self, i: usize) -> io::Result<String> {
        let n = self.arg(i)? as usize;
        let mut bytes: Vec<_> = self.words[i + 1..].iter().flat_map(|w| w.to_ne_bytes()).collect();
        if n == 0 || bytes.get(n - 1) != Some(&0) {
            return Err(malformed());
        }
        bytes.truncate(n - 1);
        String::from_utf8(bytes).map_err(|_| malformed())
    }

    fn global(&self) -> io::Result<(String, u32, u32)> {
        let interface = self.text(1)?;
        let version = self.arg(2 + (interface.len() + 1).div_ceil(4))?;
        Ok((interface, self.arg(0)?, version))
    }

    fn configured_size(&self, current: (u32, u32)) -> io::Result<(u32, u32)> {
        let (w, h) = (self.arg(0)?, self.arg(1)?);
        if w > i32::MAX as u32 || h > i32::MAX as u32 {
            return Err(malformed());
        }
        Ok((if w == 0 { current.0 } else { w }, if h == 0 { current.1 } else { h }))
    }
}

#[derive(Default)]
struct Keyboard {
    focused: bool,
    mods: u32,
    group: u32,
}

impl Keyboard {
    fn event(&mut self, e: &Event, surface: u32) -> io::Result<Option<(u32, bool, u32)>> {
        match e.op {
            1 => *self = Self { focused: e.arg(1)? == surface, ..Self::default() },
            2 if e.arg(1)? == surface => *self = Self::default(),
            3 if self.focused => return Ok(Some((e.arg(2)?, e.arg(3)? != 0, self.mods))),
            4 if self.focused => {
                self.mods = e.arg(1)? | e.arg(2)? | e.arg(3)?;
                self.group = e.arg(4)?;
            }
            _ => {}
        }
        Ok(None)
    }
}

#[derive(Default)]
struct ScrollFrame {
    position: Option<(f32, f32)>,
    axes: [f32; 2],
    discrete: [i32; 2],
    value120: [i32; 2],
    continuous: bool,
}

impl ScrollFrame {
    fn vertical(&self) -> (Option<f32>, bool) {
        // Select one representation for the entire vector. A horizontal
        // detent alone suppresses the accompanying vertical axis too.
        let lines = if self.value120 != [0; 2] {
            Some((f64::from(self.value120[0]) / 120.) as f32)
        } else if self.discrete != [0; 2] {
            Some(self.discrete[0] as f32)
        } else {
            None
        };
        (lines, self.continuous)
    }
}

#[derive(Default)]
struct Pointer {
    position: Option<(f32, f32)>,
    down: bool,
    framed: bool,
    metadata: bool,
    scroll: ScrollFrame,
}

impl Pointer {
    fn leave(&mut self) -> Option<Input> {
        self.down = false;
        self.scroll = ScrollFrame::default();
        self.position.take().map(|_| Input::Hover(None))
    }

    fn event(&mut self, e: &Event, surface: u32) -> io::Result<Option<Input>> {
        let fixed = |i| e.arg(i).map(|v| v as i32 as f32 / 256.);
        match e.op {
            0 if e.arg(1)? != surface => return Ok(self.leave()),
            0 => self.position = Some((fixed(2)?, fixed(3)?)),
            1 if e.arg(1)? == surface => return Ok(self.leave()),
            2 if self.position.is_some() => self.position = Some((fixed(1)?, fixed(2)?)),
            _ => {}
        }
        let Some((x, y)) = self.position else { return Ok(None) };
        Ok(Some(match e.op {
            2 if self.down => Input::Drag(x, y),
            0 | 2 => Input::Hover(Some((x, y))),
            3 if e.arg(2)? == 0x110 => {
                let pressed = e.arg(3)? != 0;
                if pressed == self.down {
                    return Ok(None);
                }
                self.down = pressed;
                if self.down { Input::PressDown(x, y) } else { Input::PressUp(x, y) }
            }
            4 => {
                // Wayland numbers vertical before horizontal. A diagonal
                // gesture is one vector at the first axis event's position.
                self.scroll.position.get_or_insert((x, y));
                *self.scroll.axes.get_mut(e.arg(1)? as usize).ok_or_else(malformed)? += fixed(2)?;
                if self.framed { return Ok(None); }
                return Ok(self.finish_scroll());
            }
            5 => return Ok(self.finish_scroll()), // wl_pointer.frame since v5
            6 if self.metadata => {
                self.scroll.continuous = matches!(e.arg(0)?, 1 | 2); // finger or continuous
                return Ok(None);
            }
            8 | 9 if self.metadata => {
                let axes = if e.op == 9 { &mut self.scroll.value120 } else { &mut self.scroll.discrete };
                let axis = axes.get_mut(e.arg(0)? as usize).ok_or_else(malformed)?;
                *axis = axis.saturating_add(e.arg(1)? as i32);
                return Ok(None);
            }
            _ => return Ok(None),
        }))
    }

    fn finish_scroll(&mut self) -> Option<Input> {
        let frame = std::mem::take(&mut self.scroll);
        let (x, y) = frame.position?;
        let [dy, dx] = frame.axes;
        (dx != 0. || dy != 0. || frame.value120 != [0; 2] || frame.discrete != [0; 2])
            .then_some(Input::Scroll { x, y, dx, dy })
    }
}

// The preferred scale can change while input waits for a buffer. Convert the
// whole batch to the drawing frame's pixels, leaving wheel deltas in points.
fn pointer_pixels(input: &mut [Input], scale: f32) {
    for event in input {
        match event {
            Input::Hover(Some((x, y))) | Input::PressDown(x, y) | Input::PressUp(x, y)
            | Input::Drag(x, y) | Input::Scroll { x, y, .. } => {
                *x *= scale;
                *y *= scale;
            }
            _ => {}
        }
    }
}

// A frame callback permits drawing again, never writing to the last buffer.
#[derive(Default)]
struct Pacing {
    callback: Option<u32>,
    busy: [Option<u32>; 2],
}

impl Pacing {
    fn available(&self, reconfigure: bool) -> Option<usize> {
        // A compositor can withhold callbacks while the surface is hidden.
        // Answer a configure or scale change as soon as a slot is free.
        if !reconfigure && self.callback.is_some() {
            return None;
        }
        self.busy.iter().position(Option::is_none)
    }
    fn done(&mut self, id: u32) {
        if self.callback == Some(id) {
            self.callback = None;
        }
        for slot in &mut self.busy {
            if *slot == Some(id) {
                *slot = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn configure_preserves_only_unspecified_dimensions() {
        let configure = |w, h| Event::read(&mut &message(9, 0, &[w, h, 0])[..]).unwrap().configured_size((390, 844));
        assert_eq!(configure(0, 480).unwrap(), (390, 480));
        assert_eq!(configure(768, 0).unwrap(), (768, 844));
        assert!(configure(u32::MAX, 480).is_err());
    }

    #[test]
    fn keyboard_uses_evdev_without_x11_offset_and_resets_on_leave() {
        let mut keyboard = Keyboard::default();
        let mut input = vec![];
        for bytes in [
            message(8, 1, &[0, 7, 0]),
            message(8, 4, &[1, 1, 0, 0, 0]),
            message(8, 3, &[2, 100, 30, 1]),
            message(8, 3, &[3, 101, 30, 0]),
            message(8, 2, &[4, 7]),
            message(8, 1, &[5, 7, 0]),
            message(8, 3, &[5, 110, 30, 1]),
        ] {
            let e = Event::read(&mut &bytes[..]).unwrap();
            if let Some((code, pressed, mods)) = keyboard.event(&e, 7).unwrap() {
                crate::linux::keys::key(&mut input, code, pressed, mods, None);
            }
        }
        assert_eq!(input, [Input::Text("A".into()), Input::Text("a".into())]);
    }

    #[test]
    fn bind_has_padded_name_and_native_header() {
        let mut args = vec![17];
        args.extend(string("wl_shm").unwrap());
        args.extend([1, 5]);
        let bind = message(2, 0, &args);
        assert_eq!(bind.len(), 32);
        assert_eq!(&bind[4..8], &(32u32 << 16).to_ne_bytes());
        assert_eq!(&bind[12..24], &[&7u32.to_ne_bytes()[..], b"wl_shm\0\0"].concat());
        let event = Event::read(&mut &bind[..]).unwrap();
        assert_eq!(event.global().unwrap(), ("wl_shm".into(), 17, 1));
    }

    #[test]
    fn rejects_short_unaligned_and_truncated_events() {
        for size in [4u32, 9, 12] {
            let bytes = [1u32.to_ne_bytes(), (size << 16).to_ne_bytes()].concat();
            assert!(Event::read(&mut &bytes[..]).is_err());
        }
        assert!(Event::read(&mut &message(2, 0, &[1, 256, 0])[..]).unwrap().global().is_err());
    }

    #[test]
    fn pointer_at_fractional_scale_keeps_wheel_in_points() {
        let mut pointer = Pointer::default();
        let mut send = |op, args: &[u32]| {
            let event = Event::read(&mut &message(12, op, args)[..]).unwrap();
            let mut input = pointer.event(&event, 7).unwrap().unwrap();
            pointer_pixels(std::slice::from_mut(&mut input), 1.25);
            input
        };
        assert_eq!(send(0, &[1, 7, 384, 1024]), Input::Hover(Some((1.875, 5.))));
        assert_eq!(send(3, &[2, 3, 272, 1]), Input::PressDown(1.875, 5.));
        assert_eq!(send(2, &[4, 512, 768]), Input::Drag(2.5, 3.75));
        assert_eq!(send(3, &[5, 6, 272, 0]), Input::PressUp(2.5, 3.75));
        assert_eq!(send(4, &[7, 1, (-128i32) as u32]), Input::Scroll { x: 2.5, y: 3.75, dx: -0.5, dy: 0. });
    }

    #[test]
    fn framed_scroll_uses_one_distance_source_and_forgets_it_at_frame_or_leave() {
        for metadata in [false, true] {
            let mut pointer = Pointer { framed: true, metadata, ..Pointer::default() };
            let mut send = |op, words: &[u32]| {
                let event = Event::read(&mut &message(12, op, words)[..]).unwrap();
                let origin = pointer.scroll.vertical();
                (pointer.event(&event, 7).unwrap(), origin)
            };
            let scroll = |dx, dy| Some(Input::Scroll { x: 2., y: 3., dx, dy });
            let enter = [1, 7, 512, 768];
            send(0, &enter);
            send(9, &[0, 15]);
            send(4, &[1, 0, 256]);
            send(9, &[0, 30]);
            send(4, &[1, 0, 512]);
            send(4, &[1, 1, 128]);
            assert_eq!(send(5, &[]), (scroll(0.5, 3.), (metadata.then_some(0.375), false)));
            send(9, &[1, 120]);
            send(4, &[1, 0, 256]);
            assert_eq!(send(5, &[]), (scroll(0., 1.), (metadata.then_some(0.), false)));
            send(8, &[0, (-2i32) as u32]);
            send(4, &[2, 0, (-512i32) as u32]);
            assert_eq!(send(5, &[]), (scroll(0., -2.), (metadata.then_some(-2.), false)));
            for source in [1, 2, 0, 3] {
                send(4, &[3, 0, 128]);
                send(6, &[source]);
                let continuous = metadata && matches!(source, 1 | 2);
                assert_eq!(send(5, &[]), (scroll(0., 0.5), (None, continuous)));
            }
            send(6, &[1]);
            send(7, &[4, 0]);
            assert_eq!(send(5, &[]).0, None);
            send(4, &[5, 0, 256]);
            assert_eq!(send(5, &[]), (scroll(0., 1.), (None, false)));
            send(9, &[0, 120]);
            send(1, &[6, 7]);
            send(0, &enter);
            send(4, &[7, 0, 3840]);
            assert_eq!(send(5, &[]), (scroll(0., 15.), (None, false)));
        }
    }

    #[test]
    fn leaving_while_pressed_does_not_drag_or_release_over_the_next_control() {
        let mut pointer = Pointer::default();
        let mut send = |op, args: &[u32]| {
            let event = Event::read(&mut &message(12, op, args)[..]).unwrap();
            pointer.event(&event, 7).unwrap()
        };
        send(0, &[1, 7, 195 * 256, 176 * 256]);
        assert_eq!(send(3, &[2, 1, 272, 1]), Some(Input::PressDown(195., 176.)));
        assert_eq!(send(1, &[3, 7]), Some(Input::Hover(None)));
        assert_eq!(send(2, &[4, 0, 0]), None);
        send(0, &[5, 7, 195 * 256, 220 * 256]);
        assert_eq!(send(2, &[6, 196 * 256, 220 * 256]), Some(Input::Hover(Some((196., 220.)))));
        assert_eq!(send(3, &[7, 7, 272, 0]), None);
        assert_eq!(send(3, &[8, 8, 272, 1]), Some(Input::PressDown(196., 220.)));
        assert_eq!(send(3, &[9, 9, 272, 0]), Some(Input::PressUp(196., 220.)));
    }

    #[test]
    fn callbacks_and_releases_can_arrive_in_either_order() {
        let mut pace = Pacing { callback: Some(15), busy: [Some(12), Some(14)] };
        for (id, expected) in [(15, None), (99, None), (14, Some(1))] {
            let event = Event::read(&mut &message(id, 0, &[])[..]).unwrap();
            pace.done(event.id);
            assert_eq!(pace.available(false), expected);
        }
        pace.callback = Some(16);
        pace.busy[1] = Some(14);
        pace.done(12);
        assert_eq!(pace.available(false), None);
        pace.done(16);
        assert_eq!(pace.available(false), Some(0));
    }

    #[test]
    fn resize_waits_for_a_free_buffer_but_not_a_frame_callback() {
        let mut pace = Pacing { callback: Some(15), busy: [Some(12), None] };
        assert_eq!(pace.available(true), Some(1));
        pace.busy[1] = Some(14);
        assert_eq!(pace.available(true), None);
        pace.done(12);
        assert_eq!(pace.available(true), Some(0));
        assert_eq!(pace.available(false), None);
        pace.done(15);
        assert_eq!(pace.available(false), Some(0));
    }
}
