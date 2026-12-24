use super::*;

struct Animated;

#[derive(Debug, PartialEq)]
enum Request {
    Ack(u32),
    Attach(u32),
    Damage(u32, u32),
    Frame(u32),
    Commit,
}

impl crate::Frames for Animated {
    fn needs_frame(&self) -> bool {
        true
    }

    fn frame(
        &mut self,
        _: f32,
        _: f32,
        _: f32,
        _: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        draw(inuit_gpu::Source { records: &[], masks: &[], pictures: &[], marks: &[] });
        Ok(())
    }
}

#[test]
fn configure_bypasses_callback_but_only_release_frees_a_buffer() -> io::Result<()> {
    use Request::*;
    let (socket, mut peer) = UnixStream::pair()?;
    // Deadlock guard only. Pongs, not timeouts, delimit the observed requests.
    peer.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let client = std::thread::spawn(move || {
        let c = Connection {
            socket,
            files: VecDeque::new(),
            globals: HashMap::from([
                ("wl_compositor".into(), (1, 4)),
                ("wl_shm".into(), (2, 1)),
                ("xdg_wm_base".into(), (3, 1)),
            ]),
            next: 4,
            recycled: vec![],
        };
        run_connected(Host::software(Box::new(Animated)), c)
    });
    let mut wm = 0;
    let mut xdg = 0;
    let mut top = 0;
    let surface = loop {
        let e = Event::read(&mut peer)?;
        match (e.id, e.op) {
            (REGISTRY, 0) if e.text(1)? == "xdg_wm_base" => wm = *e.words.last().unwrap(),
            (id, 2) if id == wm => xdg = e.arg(0)?,
            (id, 1) if id == xdg => top = e.arg(0)?,
            (id, 6) => break id, // initial empty commit
            _ => {}
        }
    };
    let mut step = |events: Vec<u8>| -> io::Result<Vec<Request>> {
        peer.write_all(&events)?;
        peer.write_all(&message(wm, 0, &[99]))?;
        let mut requests = vec![];
        loop {
            let e = Event::read(&mut peer)?;
            match (e.id, e.op) {
                (id, 3) if id == wm => return Ok(requests),
                (id, 4) if id == xdg => requests.push(Ack(e.arg(0)?)),
                (id, 1) if id == surface => requests.push(Attach(e.arg(0)?)),
                (id, 9) if id == surface => requests.push(Damage(e.arg(2)?, e.arg(3)?)),
                (id, 3) if id == surface => requests.push(Frame(e.arg(0)?)),
                (id, 6) if id == surface => requests.push(Commit),
                _ => {}
            }
        }
    };
    let configure = |serial, w, h| [message(top, 0, &[w, h, 0]), message(xdg, 0, &[serial])].concat();
    let first = step(configure(1, 39, 84))?;
    let [Ack(1), Attach(buffer), Damage(39, 84), Frame(callback), Commit] = first[..] else {
        panic!("initial frame: {first:?}");
    };
    let second = step(configure(2, 41, 73))?;
    let [Ack(2), Attach(other), Damage(41, 73), Commit] = second[..] else {
        panic!("resize with callback pending: {second:?}");
    };
    assert_ne!(buffer, other);
    assert_eq!(step(configure(3, 51, 64))?, [Ack(3)]);
    let third = step(message(buffer, 0, &[]))?;
    assert!(matches!(third[..], [Attach(id), Damage(51, 64), Commit] if id != other), "{third:?}");
    assert!(step(message(other, 0, &[]))?.is_empty());
    let animation = step(message(callback, 0, &[123]))?;
    assert!(matches!(animation[..], [Attach(_), Damage(51, 64), Frame(_), Commit]), "{animation:?}");
    peer.write_all(&message(top, 1, &[]))?;
    client.join().unwrap()
}
