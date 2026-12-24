use super::*;

struct Animated(std::sync::mpsc::Sender<Vec<Input>>);

#[derive(Debug, PartialEq)]
enum Request {
    ReleasePointer,
    GetPointer(u32),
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
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        if !input.is_empty() {
            self.0.send(input.to_vec()).unwrap();
        }
        draw(inuit_gpu::Source { records: &[], masks: &[], pictures: &[], marks: &[] });
        Ok(())
    }
}

#[test]
fn configure_bypasses_callback_but_only_release_frees_a_buffer() -> io::Result<()> {
    use Request::*;
    let (socket, mut peer) = UnixStream::pair()?;
    let (tx, rx) = std::sync::mpsc::channel();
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
                ("wl_seat".into(), (4, 4)),
                ("wp_viewporter".into(), (5, 1)),
                ("wp_fractional_scale_manager_v1".into(), (6, 1)),
            ]),
            next: 4,
            recycled: vec![],
        };
        run_connected(Host::software(Box::new(Animated(tx))), c)
    });
    let mut wm = 0;
    let mut xdg = 0;
    let mut top = 0;
    let (mut seat, mut manager, mut fractional) = (0, 0, 0);
    let surface = loop {
        let e = Event::read(&mut peer)?;
        match (e.id, e.op) {
            (REGISTRY, 0) if e.text(1)? == "xdg_wm_base" => wm = *e.words.last().unwrap(),
            (REGISTRY, 0) if e.text(1)? == "wl_seat" => seat = *e.words.last().unwrap(),
            (REGISTRY, 0) if e.text(1)? == "wp_fractional_scale_manager_v1" => manager = *e.words.last().unwrap(),
            (id, 1) if id == manager => fractional = e.arg(0)?,
            (id, 2) if id == wm => xdg = e.arg(0)?,
            (id, 1) if id == xdg => top = e.arg(0)?,
            (id, 6) => break id, // initial empty commit
            _ => {}
        }
    };
    peer.write_all(&message(seat, 0, &[1]))?;
    let mouse = Event::read(&mut peer)?.arg(0)?;
    let mut step = |events: Vec<u8>| -> io::Result<Vec<Request>> {
        peer.write_all(&events)?;
        peer.write_all(&message(wm, 0, &[99]))?;
        let mut requests = vec![];
        loop {
            let e = Event::read(&mut peer)?;
            match (e.id, e.op) {
                (id, 3) if id == wm => return Ok(requests),
                (id, 1) if id == mouse => requests.push(ReleasePointer),
                (id, 0) if id == seat => requests.push(GetPointer(e.arg(0)?)),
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
    // Pointer input waits behind both busy buffers. The next frame uses a new scale.
    assert!(
        step(
            [
                message(mouse, 0, &[1, surface, 12 * 256, 20 * 256]),
                message(mouse, 3, &[2, 3, 272, 1]),
                message(mouse, 4, &[4, 0, 3 * 256]),
                message(fractional, 0, &[150]),
                message(mouse, 3, &[5, 6, 272, 0]),
            ]
            .concat()
        )?
        .is_empty()
    );
    assert_eq!(step(configure(3, 51, 64))?, [Ack(3)]);
    let third = step(message(buffer, 0, &[]))?;
    assert!(matches!(third[..], [Attach(id), Damage(64, 80), Commit] if id != other), "{third:?}");
    assert_eq!(
        rx.try_recv().unwrap(),
        [
            Input::Hover(Some((15., 25.))),
            Input::PressDown(15., 25.),
            Input::Scroll { x: 15., y: 25., dx: 0., dy: 3. },
            Input::PressUp(15., 25.),
        ]
    );
    assert!(step(message(other, 0, &[]))?.is_empty());
    // Disconnect while held, without a leave or release. The new pointer
    // enters the same location and must not complete the old press.
    assert!(step(message(mouse, 3, &[7, 8, 272, 1]))?.is_empty());
    assert_eq!(step(message(seat, 0, &[0]))?, [ReleasePointer]);
    let [GetPointer(new)] = step(message(seat, 0, &[1]))?[..] else { panic!("missing pointer") };
    assert!(step(message(new, 0, &[9, surface, 12 * 256, 20 * 256]))?.is_empty());
    assert!(step(message(new, 3, &[10, 11, 272, 0]))?.is_empty());
    let animation = step(message(callback, 0, &[123]))?;
    assert!(matches!(animation[..], [Attach(_), Damage(64, 80), Frame(_), Commit]), "{animation:?}");
    assert_eq!(
        rx.try_recv().unwrap(),
        [Input::PressDown(15., 25.), Input::Hover(None), Input::Hover(Some((15., 25.)))]
    );
    peer.write_all(&message(top, 1, &[]))?;
    client.join().unwrap()
}
