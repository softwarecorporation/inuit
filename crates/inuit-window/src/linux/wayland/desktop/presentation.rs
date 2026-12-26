//! Optional diagnostics only. Neither feedback nor its absence paces drawing.
use super::{Buffer, Connection, DISPLAY, Event, REGISTRY};
use crate::linux::monotonic_ns;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::io::{self, Write};
use std::rc::Rc;

const INTERFACE: &str = "wp_presentation";
const LIMIT: usize = 8;

// Feedback can precede clock_id and outlive the binding that requested it.
type Clock = Rc<OnceCell<u32>>;

pub(super) struct Trace<'a> {
    log: &'a mut dyn Write,
    manager: Option<(u32, u32)>, // registry name, bound object
    clock: Clock,
    serial: u64,
    // Keep even completed objects against the limit until wl_display.delete_id.
    feedback: HashMap<u32, Option<(u64, Clock)>>,
    // Storage can return before the outcome, then serve a different commit.
    buffers: [Option<(u32, u64)>; 2],
}

impl<'a> Trace<'a> {
    pub(super) fn bind(c: &mut Connection, log: &'a mut dyn Write) -> io::Result<Self> {
        let manager = match c.globals.get(INTERFACE).copied() {
            Some((name, 1..)) => Some((name, c.bind(INTERFACE, 1)?)),
            _ => None,
        };
        Ok(Self { log, manager, clock: Clock::default(), serial: 0, feedback: HashMap::new(), buffers: [None; 2] })
    }

    pub(super) fn commit(&mut self, c: &mut Connection, surface: u32, slot: usize, buffer: &Buffer) -> io::Result<()> {
        let request = match self.manager {
            None => Err("unavailable"),
            Some(_) if self.feedback.len() >= LIMIT => Err("limit"),
            Some((_, manager)) => {
                // Unlike Connection::create, feedback takes the new ID last.
                let id = c.id();
                c.send(manager, 1, &[surface, id])?;
                Ok(id)
            }
        };
        c.send(surface, 6, &[])?;
        self.serial += 1;
        let frame = self.serial;
        self.buffers[slot] = Some((buffer.id, frame));
        let (w, h) = buffer.size;
        let _ = writeln!(self.log, "wayland frame={frame} submitted buffer={} size={w}x{h} monotonic_ns={}", buffer.id, monotonic_ns());
        match request {
            Ok(id) => { self.feedback.insert(id, Some((frame, self.clock.clone()))); }
            Err(reason) => { let _ = writeln!(self.log, "wayland frame={frame} unknown reason={reason}"); }
        }
        Ok(())
    }

    pub(super) fn observe(&mut self, c: &mut Connection, e: &Event) -> io::Result<()> {
        match (e.id, e.op) {
            (REGISTRY, 1) => {
                if let Some((name, manager)) = self.manager && name == e.arg(0)? {
                    c.send(manager, 0, &[])?; // Existing feedback objects remain valid.
                    self.manager = None;
                    self.clock = Clock::default();
                }
            }
            (REGISTRY, 0) if self.manager.is_none() => {
                let (interface, name, version) = e.global()?;
                if interface == INTERFACE && version >= 1 {
                    self.manager = Some((name, c.bind_named(INTERFACE, name, 1)?));
                }
            }
            (DISPLAY, 1) => {
                if let Some(Some((frame, _))) = self.feedback.remove(&e.arg(0)?) {
                    let _ = writeln!(self.log, "wayland frame={frame} unknown reason=deleted");
                }
            }
            (id, 0) if self.manager.is_some_and(|(_, object)| object == id) => {
                let _ = self.clock.set(e.arg(0)?);
            }
            (id, 0) if e.words.is_empty() => {
                for slot in &mut self.buffers {
                    if let Some((buffer, frame)) = *slot && buffer == id {
                        *slot = None;
                        let _ = writeln!(self.log, "wayland frame={frame} released buffer={id} monotonic_ns={}", monotonic_ns());
                    }
                }
            }
            // sync_output (opcode 0) is not a terminal event.
            (id, 1 | 2) => {
                let Some((frame, clock)) = self.feedback.get_mut(&id).and_then(Option::take) else { return Ok(()) };
                match (e.op, e.words.as_slice(), clock.get()) {
                    (2, [], _) => { let _ = writeln!(self.log, "wayland frame={frame} discarded"); }
                    (1, &[hi, lo, ns, refresh, sh, sl, flags], Some(clock)) if ns < 1_000_000_000 => {
                        let sec = (u64::from(hi) << 32) | u64::from(lo);
                        let seq = (u64::from(sh) << 32) | u64::from(sl);
                        let _ = writeln!(self.log, "wayland frame={frame} presented clock_id={clock} time={sec}.{ns:09} refresh_ns={refresh} sequence={seq} flags={flags:#x}");
                    }
                    _ => { let _ = writeln!(self.log, "wayland frame={frame} unknown reason=invalid_feedback"); }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

impl Drop for Trace<'_> {
    fn drop(&mut self) {
        for (frame, _) in self.feedback.values().flatten() {
            let _ = writeln!(self.log, "wayland frame={frame} unknown reason=shutdown");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::os::unix::net::UnixStream;

    fn pair() -> io::Result<(Connection, UnixStream, Buffer)> {
        let (socket, peer) = UnixStream::pair()?;
        peer.set_read_timeout(Some(std::time::Duration::from_secs(2)))?;
        let c = Connection {
            socket, files: Default::default(), seats: Default::default(),
            globals: HashMap::from([(INTERFACE.into(), (17, 2))]),
            next: 10, recycled: vec![],
        };
        Ok((c, peer, Buffer { file: File::open("/dev/null")?, id: 9, size: (20, 30), repair: [0; 4] }))
    }

    #[test]
    fn late_presentation_belongs_to_the_commit_not_the_reused_buffer() -> io::Result<()> {
        let (mut c, mut peer, buffer) = pair()?;
        let mut log = Vec::new();
        let mut trace = Trace::bind(&mut c, &mut log)?;
        let bind = Event::read(&mut peer)?;
        assert_eq!(bind.text(1)?, INTERFACE);
        assert!(bind.words.ends_with(&[1, 10]));
        trace.observe(&mut c, &Event { id: 10, op: 0, words: vec![4] })?;
        for id in [11, 12] {
            trace.commit(&mut c, 8, 0, &buffer)?;
            let request = Event::read(&mut peer)?;
            assert_eq!((request.id, request.op, request.words), (10, 1, vec![8, id]));
            let commit = Event::read(&mut peer)?;
            assert_eq!((commit.id, commit.op), (8, 6));
            trace.observe(&mut c, &Event { id: 9, op: 0, words: vec![] })?;
        }
        trace.observe(&mut c, &Event { id: 12, op: 2, words: vec![] })?;
        trace.observe(&mut c, &Event { id: 11, op: 0, words: vec![7] })?;
        trace.observe(&mut c, &Event { id: 11, op: 1, words: vec![1, 3, 42, 0, 2, 1, 5] })?;
        drop(trace);
        let log = String::from_utf8(log).unwrap();
        assert_eq!(log.lines().count(), 6);
        assert!(log.contains("frame=1 released buffer=9"));
        assert!(log.contains("frame=2 released buffer=9"));
        assert!(log.contains("frame=2 discarded"));
        assert!(log.contains("frame=1 presented clock_id=4 time=4294967299.000000042 refresh_ns=0 sequence=8589934593 flags=0x5"));
        Ok(())
    }

    #[test]
    fn replacement_clock_does_not_relabel_pending_feedback() -> io::Result<()> {
        let (mut c, _peer, buffer) = pair()?;
        let mut log = Vec::new();
        let mut trace = Trace::bind(&mut c, &mut log)?;
        trace.observe(&mut c, &Event { id: 10, op: 0, words: vec![4] })?;
        trace.commit(&mut c, 8, 0, &buffer)?;
        trace.observe(&mut c, &Event { id: 9, op: 0, words: vec![] })?;
        trace.observe(&mut c, &Event { id: REGISTRY, op: 1, words: vec![17] })?;
        let mut words = vec![18];
        words.extend(super::super::string(INTERFACE)?);
        words.push(1);
        trace.observe(&mut c, &Event { id: REGISTRY, op: 0, words })?;
        // The next commit can precede the replacement's clock announcement.
        trace.commit(&mut c, 8, 0, &buffer)?;
        trace.observe(&mut c, &Event { id: 12, op: 0, words: vec![1] })?;
        for id in [13, 11] {
            trace.observe(&mut c, &Event { id, op: 1, words: vec![0, 3, 42, 0, 0, 0, 0] })?;
        }
        drop(trace);
        let log = String::from_utf8(log).unwrap();
        assert!(log.contains("frame=2 presented clock_id=1 "));
        assert!(log.contains("frame=1 presented clock_id=4 "));
        Ok(())
    }

    #[test]
    fn feedback_budget_recovers_only_after_delete_id() -> io::Result<()> {
        let (mut c, _peer, buffer) = pair()?;
        let mut log = Vec::new();
        let mut trace = Trace::bind(&mut c, &mut log)?;
        for _ in 0..LIMIT {
            trace.commit(&mut c, 8, 0, &buffer)?;
            trace.observe(&mut c, &Event { id: 9, op: 0, words: vec![] })?;
        }
        trace.observe(&mut c, &Event { id: 11, op: 2, words: vec![] })?;
        trace.commit(&mut c, 8, 0, &buffer)?;
        trace.observe(&mut c, &Event { id: DISPLAY, op: 1, words: vec![11] })?;
        trace.commit(&mut c, 8, 1, &Buffer { id: 7, ..buffer })?;
        drop(trace);
        let log = String::from_utf8(log).unwrap();
        assert!(log.contains(&format!("frame={} unknown reason=limit", LIMIT + 1)));
        assert!(log.contains(&format!("frame={} unknown reason=shutdown", LIMIT + 2)));
        assert_eq!(log.matches("reason=shutdown").count(), LIMIT);
        Ok(())
    }
}
