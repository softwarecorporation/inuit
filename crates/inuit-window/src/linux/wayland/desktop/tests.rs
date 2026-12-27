use super::*;

struct Animated(std::sync::mpsc::Sender<Vec<Input>>, std::sync::mpsc::Sender<Vec<usize>>);

#[derive(Debug, PartialEq)]
enum Request {
    ReleasePointer,
    GetPointer(u32),
    Ack(u32),
    Destroy(u32),
    Attach(u32),
    Damage(u32, u32),
    Frame(u32),
    Commit,
}

impl crate::Frames for Animated {
    fn needs_frame(&self) -> bool {
        true
    }

    fn frame_with_repeats(&mut self, width: f32, height: f32, scale: f32, input: &[Input], repeats: &[usize], draw: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String> {
        if !repeats.is_empty() {
            self.1.send(repeats.to_vec()).unwrap();
        }
        self.frame(width, height, scale, input, draw)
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

struct Session {
    peer: UnixStream,
    client: std::thread::JoinHandle<io::Result<()>>,
    rx: std::sync::mpsc::Receiver<Vec<Input>>,
    repeats: std::sync::mpsc::Receiver<Vec<usize>>,
    wm: u32,
    seat: u32,
    surface: u32,
    top: u32,
    xdg: u32,
    fractional: u32,
}

fn session(seats: VecDeque<(u32, u32)>) -> io::Result<Session> {
    session_with_files(seats, VecDeque::new())
}

fn session_with_files(seats: VecDeque<(u32, u32)>, files: VecDeque<File>) -> io::Result<Session> {
    session_with(seats, files, |animated| Box::new(animated))
}

fn session_with(
    seats: VecDeque<(u32, u32)>,
    files: VecDeque<File>,
    frames: impl FnOnce(Animated) -> Box<dyn crate::Frames> + Send + 'static,
) -> io::Result<Session> {
    let (socket, mut peer) = UnixStream::pair()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let (indices, repeats) = std::sync::mpsc::channel();
    // Deadlock guard only. Pongs, not timeouts, delimit the observed requests.
    peer.set_read_timeout(Some(std::time::Duration::from_secs(10)))?;
    let client = std::thread::spawn(move || {
        let c = Connection {
            socket,
            files,
            globals: HashMap::from([
                ("wl_compositor".into(), (1, 4)),
                ("wl_shm".into(), (2, 1)),
                ("xdg_wm_base".into(), (3, 1)),
                ("wp_viewporter".into(), (5, 1)),
                ("wp_fractional_scale_manager_v1".into(), (6, 1)),
            ]),
            seats,
            next: 4,
            recycled: vec![],
        };
        let host: Host = Host::software(frames(Animated(tx, indices)));
        run_connected(host, c)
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
    Ok(Session { peer, client, rx, repeats, wm, seat, surface, top, xdg, fractional })
}

const MAP: &[u8] = b"xkb_keymap { xkb_keycodes { <AD01> = 24; <AD02> = 25; };
    xkb_types { type \"ONE_LEVEL\" { modifiers = None; }; }; xkb_compatibility { };
    xkb_symbols { key <AD01> { [ q ], repeat=yes }; key <AD02> { [ w ], repeat=yes }; }; };\0";

fn map_file(map: &[u8]) -> io::Result<File> {
    // SAFETY: the name is terminated and the new descriptor belongs to this test.
    let fd = unsafe { libc::memfd_create(c"keymap".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 { return Err(io::Error::last_os_error()); }
    let file = unsafe { File::from_raw_fd(fd) };
    file.write_all_at(map, 0)?;
    Ok(file)
}

fn frame(peer: &mut UnixStream, surface: u32) -> io::Result<(u32, u32)> {
    let mut buffer = 0;
    loop {
        let e = Event::read(peer)?;
        if e.id == surface && e.op == 1 { buffer = e.arg(0)?; }
        if e.id == surface && e.op == 3 { return Ok((buffer, e.arg(0)?)); }
    }
}

#[test]
fn animation_takes_the_whole_queued_tap_without_waiting_for_a_fragment() -> io::Result<()> {
    let Session { mut peer, client, rx, seat, surface, top, xdg, .. } = session([(4, 5)].into())?;
    peer.write_all(&message(seat, 0, &[1]))?;
    let mouse = Event::read(&mut peer)?.arg(0)?;
    peer.write_all(&message(xdg, 0, &[1]))?;
    let (buffer, callback) = frame(&mut peer, surface)?;
    // The tap follows more than the old 256-message limit. Withhold the
    // rest of the next motion until the client has drawn the tap.
    let motion = message(mouse, 2, &[8, 768, 1024]);
    peer.write_all(&[
        message(callback, 0, &[2]),
        message(mouse, 0, &[3, surface, 256, 512]),
        message(mouse, 2, &[3, 256, 512]).repeat(1024),
        message(mouse, 3, &[4, 5, 272, 1]),
        message(mouse, 5, &[]),
        message(mouse, 3, &[6, 7, 272, 0]),
        message(mouse, 5, &[]),
        motion[..4].to_vec(),
    ].concat())?;
    let (_, next) = frame(&mut peer, surface)?;
    let events = rx.try_recv().unwrap();
    assert_eq!(events[1025..], [Input::PressDown(1., 2.), Input::PressUp(1., 2.)]);
    peer.write_all(&motion[4..])?;
    peer.write_all(&message(buffer, 0, &[]))?;
    peer.write_all(&message(next, 0, &[9]))?;
    frame(&mut peer, surface)?;
    assert_eq!(rx.try_recv().unwrap(), [Input::Hover(Some((3., 4.)))]);
    peer.write_all(&message(top, 1, &[]))?;
    client.join().unwrap()
}

#[test]
fn release_before_frame_callback_discards_overdue_repeat() -> io::Result<()> {
    let Session { mut peer, client, rx, repeats, wm, seat, surface, top, xdg, .. } =
        session_with_files([(4, 5)].into(), [map_file(MAP)?].into())?;
    peer.write_all(&message(seat, 0, &[3]))?;
    let mouse = Event::read(&mut peer)?.arg(0)?;
    let keyboard = Event::read(&mut peer)?.arg(0)?;
    peer.write_all(&message(keyboard, 0, &[1, MAP.len() as u32]))?;
    peer.write_all(&message(keyboard, 5, &[10, 0]))?;
    peer.write_all(&message(keyboard, 1, &[1, surface, 0]))?;
    peer.write_all(&message(keyboard, 3, &[2, 3, 16, 1]))?;
    peer.write_all(&message(xdg, 0, &[4]))?;
    let (buffer, callback) = frame(&mut peer, surface)?;
    assert_eq!(rx.try_recv().unwrap(), [Input::Text("q".into())]);
    // Zero delay makes the timer due immediately, but the first frame is
    // still pending. Release q and switch to w before allowing another draw.
    peer.write_all(&message(keyboard, 3, &[5, 6, 16, 0]))?;
    peer.write_all(&message(keyboard, 3, &[7, 8, 17, 1]))?;
    peer.write_all(&message(callback, 0, &[9]))?;
    let (_, next) = frame(&mut peer, surface)?;
    assert_eq!(rx.try_recv().unwrap(), [Input::Text("w".into())]);
    // The pong proves the host started the batch. Later motion must not
    // extend it and starve the new owner's repeat.
    peer.write_all(&message(mouse, 0, &[9, surface, 256, 512]))?;
    peer.write_all(&message(buffer, 0, &[]))?;
    let motions = 1024;
    let burst = message(mouse, 2, &[11, 512, 768]).repeat(motions);
    peer.write_all(&[message(next, 0, &[10]), message(wm, 0, &[11]), burst.clone()].concat())?;
    loop {
        let e = Event::read(&mut peer)?;
        if e.id == wm && e.op == 3 { break; }
    }
    peer.write_all(&burst)?;
    frame(&mut peer, surface)?;
    peer.write_all(&message(top, 1, &[]))?;
    client.join().unwrap()?;
    let events = rx.try_recv().unwrap();
    assert_eq!(repeats.try_iter().collect::<Vec<_>>(), [vec![events.len() - 1]]);
    assert_eq!(events.first(), Some(&Input::Hover(Some((1., 2.)))));
    assert_eq!(events.last(), Some(&Input::Text("w".into())));
    assert_eq!(events.len(), motions + 2);
    Ok(())
}

#[test]
fn unplug_discards_in_flight_keymap_and_overdue_repeat() -> io::Result<()> {
    let fresh = std::str::from_utf8(MAP).unwrap().replace("[ q ]", "[ z ]");
    let files = [map_file(MAP)?, map_file(MAP)?, map_file(fresh.as_bytes())?];
    let Session { mut peer, client, rx, seat, surface, top, xdg, .. } =
        session_with_files([(4, 5)].into(), files.into())?;
    peer.write_all(&message(seat, 0, &[2]))?;
    let old = Event::read(&mut peer)?.arg(0)?;
    peer.write_all(&message(old, 0, &[1, MAP.len() as u32]))?;
    peer.write_all(&message(old, 5, &[10, 0]))?;
    peer.write_all(&message(old, 1, &[1, surface, 0]))?;
    peer.write_all(&message(old, 3, &[2, 3, 16, 1]))?;
    peer.write_all(&message(xdg, 0, &[4]))?;
    let (_, callback) = frame(&mut peer, surface)?;
    assert_eq!(rx.try_recv().unwrap(), [Input::Text("q".into())]);
    // The server sent one last map before it received wl_keyboard.release.
    peer.write_all(&message(seat, 0, &[0]))?;
    peer.write_all(&message(old, 0, &[1, MAP.len() as u32]))?;
    peer.write_all(&message(old, 3, &[5, 6, 17, 1]))?;
    loop {
        let e = Event::read(&mut peer)?;
        if e.id == old && e.op == 0 { break; }
    }
    peer.write_all(&message(DISPLAY, 1, &[old]))?;
    peer.write_all(&message(seat, 0, &[2]))?;
    let new = Event::read(&mut peer)?.arg(0)?;
    assert_eq!(new, old);
    peer.write_all(&message(new, 0, &[1, fresh.len() as u32]))?;
    // Reusing the object ID does not restore its old keyboard focus.
    peer.write_all(&message(new, 3, &[6, 7, 17, 1]))?;
    peer.write_all(&message(new, 1, &[7, surface, 0]))?;
    peer.write_all(&message(new, 3, &[8, 9, 16, 1]))?;
    peer.write_all(&message(callback, 0, &[10]))?;
    frame(&mut peer, surface)?;
    peer.write_all(&message(top, 1, &[]))?;
    client.join().unwrap()?;
    assert_eq!(rx.try_recv().unwrap(), [Input::Text("z".into())]);
    Ok(())
}

#[test]
fn legacy_keymap_can_arrive_after_several_seat_changes() -> io::Result<()> {
    let fresh = std::str::from_utf8(MAP).unwrap().replace("[ q ]", "[ z ]");
    let files = [map_file(MAP)?, map_file(fresh.as_bytes())?];
    let Session { mut peer, client, rx, mut seat, surface, top, xdg, .. } =
        session_with_files([(4, 1), (7, 2), (8, 5)].into(), files.into())?;
    peer.write_all(&message(seat, 0, &[3]))?;
    let pointer = Event::read(&mut peer)?.arg(0)?;
    let old = Event::read(&mut peer)?.arg(0)?;
    let mut keyboard = old;
    for name in [4, 7] {
        peer.write_all(&message(REGISTRY, 1, &[name]))?;
        let bind = Event::read(&mut peer)?;
        assert_eq!((bind.id, bind.op), (REGISTRY, 0));
        seat = *bind.words.last().unwrap();
        peer.write_all(&message(seat, 0, &[2]))?;
        keyboard = Event::read(&mut peer)?.arg(0)?;
    }
    // A late pointer enter also has opcode zero but owns no descriptor.
    peer.write_all(&message(pointer, 0, &[1, surface, 256, 512]))?;
    peer.write_all(&message(old, 0, &[1, MAP.len() as u32]))?;
    peer.write_all(&message(keyboard, 0, &[1, fresh.len() as u32]))?;
    peer.write_all(&message(keyboard, 1, &[2, surface, 0]))?;
    peer.write_all(&message(keyboard, 3, &[3, 4, 16, 1]))?;
    peer.write_all(&message(xdg, 0, &[5]))?;
    peer.write_all(&message(top, 1, &[]))?;
    client.join().unwrap()?;
    assert_eq!(rx.try_recv().unwrap(), [Input::Text("z".into())]);
    Ok(())
}

#[test]
fn only_the_current_surface_receives_pointer_and_keyboard_input() -> io::Result<()> {
    let Session { mut peer, client, rx, seat, surface, top, xdg, .. } = session([(4, 5)].into())?;
    peer.write_all(&message(seat, 0, &[3]))?;
    let mouse = Event::read(&mut peer)?.arg(0)?;
    let keyboard = Event::read(&mut peer)?.arg(0)?;
    let other = surface + 100;
    // Switch surfaces with a press, an unfinished wheel frame and Shift held.
    for event in [
        message(mouse, 0, &[1, surface, 256, 512]),
        message(mouse, 3, &[2, 0, 272, 1]),
        message(mouse, 4, &[0, 0, 256]),
        message(keyboard, 1, &[3, surface, 0]),
        message(keyboard, 3, &[4, 0, 42, 1]),
        message(keyboard, 4, &[5, 1, 0, 0, 0]),
        message(mouse, 0, &[6, other, 768, 1024]),
        message(keyboard, 1, &[7, other, 0]),
        message(mouse, 5, &[]),
        message(mouse, 3, &[8, 0, 272, 0]),
        message(keyboard, 3, &[9, 0, 30, 1]),
        // Late leaves for the other surface cannot interrupt fresh focus.
        message(mouse, 0, &[10, surface, 512, 768]),
        message(keyboard, 1, &[11, surface, 0]),
        message(mouse, 1, &[12, other]),
        message(keyboard, 2, &[13, other]),
        message(keyboard, 3, &[14, 0, 30, 1]),
        message(keyboard, 2, &[15, surface]),
        message(keyboard, 3, &[16, 0, 48, 1]),
        message(mouse, 3, &[17, 0, 272, 1]),
        message(mouse, 3, &[18, 0, 272, 0]),
        message(xdg, 0, &[19]),
        message(top, 1, &[]),
    ] { peer.write_all(&event)?; }
    client.join().unwrap()?;
    let shift = |pressed| Input::Key(Key::Modifier { modifier: "shift", pressed });
    assert_eq!(rx.try_recv().unwrap(), [
        Input::Hover(Some((1., 2.))), Input::PressDown(1., 2.), shift(true),
        Input::Hover(None), shift(false), Input::Hover(Some((2., 3.))),
        Input::Text("a".into()), Input::PressDown(2., 3.), Input::PressUp(2., 3.),
    ]);
    Ok(())
}

#[test]
fn seat_handoff_cancels_press_and_releases_shift_before_new_input() -> io::Result<()> {
    let Session { mut peer, client, rx, wm, seat, surface, top, xdg, .. } = session([(4, 5), (8, 4)].into())?;
    peer.write_all(&message(seat, 0, &[3]))?;
    let mouse = Event::read(&mut peer)?.arg(0)?;
    let keyboard = Event::read(&mut peer)?.arg(0)?;
    peer.write_all(&message(keyboard, 1, &[1, surface, 0]))?;
    peer.write_all(&message(keyboard, 3, &[2, 3, 42, 1]))?;
    peer.write_all(&message(keyboard, 4, &[3, 1, 0, 0, 0]))?;
    peer.write_all(&message(mouse, 0, &[4, surface, 12 * 256, 20 * 256]))?;
    peer.write_all(&message(mouse, 3, &[5, 6, 272, 1]))?;
    // An unfinished v5 wheel frame must not leak into the next seat.
    peer.write_all(&message(mouse, 4, &[6, 0, 256]))?;
    // Removing an inactive seat must not disturb Shift. The active seat
    // then vanishes without sending leave, capabilities or a key release.
    let mut args = vec![7];
    args.extend(string("wl_seat")?);
    args.push(4);
    peer.write_all(&message(REGISTRY, 0, &args))?;
    peer.write_all(&message(REGISTRY, 1, &[7]))?;
    peer.write_all(&message(mouse, 2, &[6, 15 * 256, 24 * 256]))?;
    peer.write_all(&message(keyboard, 3, &[6, 7, 30, 1]))?;
    peer.write_all(&message(wm, 0, &[10]))?;
    let pong = Event::read(&mut peer)?;
    assert_eq!((pong.id, pong.op), (wm, 3));
    peer.write_all(&message(REGISTRY, 1, &[4]))?;
    peer.write_all(&message(mouse, 3, &[7, 8, 272, 0]))?;
    peer.write_all(&message(keyboard, 3, &[7, 8, 30, 1]))?;
    peer.write_all(&message(wm, 0, &[11]))?;
    let release = Event::read(&mut peer)?;
    assert_eq!((release.id, release.op), (mouse, 1));
    let release = Event::read(&mut peer)?;
    assert_eq!((release.id, release.op), (keyboard, 0));
    let release = Event::read(&mut peer)?;
    assert_eq!((release.id, release.op), (seat, 3));
    let bind = Event::read(&mut peer)?;
    assert_eq!((bind.id, bind.op, bind.arg(0)?), (REGISTRY, 0, 8));
    let replacement = *bind.words.last().unwrap();
    let pong = Event::read(&mut peer)?;
    assert_eq!((pong.id, pong.op), (wm, 3));
    peer.write_all(&message(replacement, 0, &[3]))?;
    let pointer = Event::read(&mut peer)?.arg(0)?;
    let new = Event::read(&mut peer)?.arg(0)?;
    // Re-enter at the same point. An unmatched release cannot finish the old press.
    peer.write_all(&message(pointer, 0, &[7, surface, 12 * 256, 20 * 256]))?;
    peer.write_all(&message(pointer, 3, &[8, 9, 272, 0]))?;
    peer.write_all(&message(pointer, 3, &[9, 10, 272, 1]))?;
    peer.write_all(&message(pointer, 3, &[10, 11, 272, 0]))?;
    // The replacement is v4: it never sends wl_pointer.frame.
    peer.write_all(&message(pointer, 4, &[11, 1, 64]))?;
    peer.write_all(&message(new, 1, &[11, surface, 0]))?;
    peer.write_all(&message(new, 3, &[12, 13, 30, 1]))?;
    peer.write_all(&message(xdg, 0, &[7]))?;
    peer.write_all(&message(top, 1, &[]))?;
    client.join().unwrap()?;
    let shift = |pressed| Input::Key(Key::Modifier { modifier: "shift", pressed });
    assert_eq!(rx.try_recv().unwrap(), [
        shift(true), Input::Hover(Some((12., 20.))), Input::PressDown(12., 20.), Input::Drag(15., 24.), Input::Text("A".into()),
        Input::Hover(None), shift(false), Input::Hover(Some((12., 20.))),
        Input::PressDown(12., 20.), Input::PressUp(12., 20.),
        Input::Scroll { x: 12., y: 20., dx: 0.25, dy: 0. }, Input::Text("a".into()),
    ]);
    Ok(())
}

#[test]
fn configure_bypasses_callback_but_only_release_frees_a_buffer() -> io::Result<()> {
    use Request::*;
    let Session { mut peer, client, rx, wm, seat, surface, top, xdg, fractional, .. } = session([(4, 5)].into())?;
    peer.write_all(&message(seat, 0, &[1]))?;
    let mouse = Event::read(&mut peer)?.arg(0)?;
    let mut buffers = Vec::new();
    // A queued ping can now be answered before an animation draws. Wait
    // for the commit itself on those steps; keep pongs for the other steps.
    let mut exchange = |events: Vec<u8>, animation: bool| -> io::Result<Vec<Request>> {
        peer.write_all(&events)?;
        if !animation { peer.write_all(&message(wm, 0, &[99]))?; }
        let mut requests = vec![];
        loop {
            let e = Event::read(&mut peer)?;
            match (e.id, e.op) {
                (id, 3) if id == wm => return Ok(requests),
                (id, 1) if id == mouse => requests.push(ReleasePointer),
                (id, 0) if id == seat => requests.push(GetPointer(e.arg(0)?)),
                (id, 4) if id == xdg => requests.push(Ack(e.arg(0)?)),
                (id, 0) if buffers.contains(&id) => requests.push(Destroy(id)),
                (id, 1) if id == surface => {
                    buffers.push(e.arg(0)?);
                    requests.push(Attach(e.arg(0)?));
                }
                (id, 9) if id == surface => requests.push(Damage(e.arg(2)?, e.arg(3)?)),
                (id, 3) if id == surface => requests.push(Frame(e.arg(0)?)),
                (id, 6) if id == surface => {
                    requests.push(Commit);
                    if animation { return Ok(requests); }
                }
                _ => {}
            }
        }
    };
    let mut step = |events| exchange(events, false);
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
                message(mouse, 4, &[4, 0, 2 * 256]),
                message(mouse, 4, &[4, 1, (-128i32) as u32]),
                message(mouse, 4, &[4, 0, 256]),
                message(mouse, 5, &[]),
                // A second pointer frame in the same draw. axis_discrete
                // describes the step, not an extra delta.
                message(mouse, 8, &[0, (-1i32) as u32]),
                message(mouse, 4, &[5, 0, (-2688i32) as u32]),
                message(mouse, 5, &[]),
                message(fractional, 0, &[150]),
                message(mouse, 3, &[5, 6, 272, 0]),
            ]
            .concat()
        )?
        .is_empty()
    );
    assert_eq!(step(configure(3, 51, 64))?, [Ack(3)]);
    let third = step(message(buffer, 0, &[]))?;
    let [Destroy(old), Attach(left), Damage(64, 80), Commit] = third[..] else { panic!("{third:?}") };
    assert_eq!(old, buffer);
    assert_ne!(left, other);
    assert_eq!(
        rx.try_recv().unwrap(),
        [
            Input::Hover(Some((15., 25.))),
            Input::PressDown(15., 25.),
            Input::Scroll { x: 15., y: 25., dx: -0.5, dy: 3. },
            Input::Scroll { x: 15., y: 25., dx: 0., dy: -10.5 },
            Input::PressUp(15., 25.),
        ]
    );
    // The old size is obsolete even if no more frame callbacks arrive.
    assert_eq!(step(message(other, 0, &[]))?, [Destroy(other)]);
    // Disconnect while held, without a leave or release. The new pointer
    // enters the same location and must not complete the old press.
    assert!(step(message(mouse, 3, &[7, 8, 272, 1]))?.is_empty());
    assert_eq!(step(message(seat, 0, &[0]))?, [ReleasePointer]);
    let [GetPointer(new)] = step(message(seat, 0, &[1]))?[..] else { panic!("missing pointer") };
    assert!(step(message(new, 0, &[9, surface, 12 * 256, 20 * 256]))?.is_empty());
    assert!(step(message(new, 3, &[10, 11, 272, 0]))?.is_empty());
    let animation = exchange(message(callback, 0, &[123]), true)?;
    let [Attach(right), Frame(next), Commit] = animation[..] else { panic!("{animation:?}") };
    assert_eq!(
        rx.try_recv().unwrap(),
        [Input::PressDown(15., 25.), Input::Hover(None), Input::Hover(Some((15., 25.)))]
    );
    // Resize into the second slot. Once both releases arrive, prefer its
    // matching buffer over allocating another one in the empty first slot.
    let mut step = |events| exchange(events, false);
    assert_eq!(step(configure(4, 80, 88))?, [Ack(4)]);
    let resized = step(message(right, 0, &[]))?;
    let [Destroy(old), Attach(current), Damage(100, 110), Commit] = resized[..] else { panic!("{resized:?}") };
    assert_eq!(old, right);
    assert_eq!(step(message(left, 0, &[]))?, [Destroy(left)]);
    assert!(step(message(current, 0, &[]))?.is_empty());
    let resumed = exchange(message(next, 0, &[124]), true)?;
    assert!(matches!(resumed[..], [Attach(id), Frame(_), Commit] if id == current), "{resumed:?}");
    peer.write_all(&message(top, 1, &[]))?;
    client.join().unwrap()
}

#[test]
fn returned_buffer_repairs_missed_frames_without_redamaging_the_surface() -> io::Result<()> {
    use inuit_scene::DrawRecord;
    const MASKS: &[inuit_text::MaskPage<'_>] = &[
        inuit_text::MaskPage { width: 3, height: 3, pixels: &[255, 255, 255, 0, 255, 0, 0, 255, 0] },
    ];
    fn scene(i: usize) -> [DrawRecord; 3] {
        let background = [0., 0., 24., 12.];
        let a = [if i == 0 { 2. } else { 4. }, 1., 3., 3.];
        let b = [if i < 2 { 14. } else { 17. }, 7., 2., 3.];
        [
            DrawRecord::fill(background, background, 0x123456ff),
            DrawRecord { op: inuit_scene::op::BLIT, detail: [0., 0., 3., 3.], ..DrawRecord::fill(a, a, 0xff000080) },
            DrawRecord::fill(b, b, 0x00ff0080),
        ]
    }
    struct Moving(usize);
    impl crate::Frames for Moving {
        fn needs_frame(&self) -> bool { true }
        fn frame(&mut self, _: f32, _: f32, _: f32, _: &[Input], draw: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String> {
            if self.0 == 4 {
                draw(inuit_gpu::Source { records: &scene(0), masks: MASKS, pictures: &[], marks: &[1] });
            }
            draw(inuit_gpu::Source { records: &scene(self.0), masks: MASKS, pictures: &[], marks: &[1] });
            self.0 += 1;
            Ok(())
        }
    }
    let Session { peer, client, surface, top, xdg, .. } = session_with(VecDeque::new(), VecDeque::new(), |_| Box::new(Moving(0)))?;
    // Receive the actual pool descriptors rather than inspecting the client's target.
    let mut c = Connection {
        socket: peer, files: VecDeque::new(), globals: HashMap::new(), seats: VecDeque::new(), next: 0, recycled: vec![],
    };
    c.send(top, 0, &[24, 12, 0])?;
    c.send(xdg, 0, &[1])?;
    let mut buffers = HashMap::new();
    let mut ids = vec![];
    let mut callback = 0;
    // A, B, B, A, B. A stays busy across two disjoint moves and returns
    // for a no-op. The final double draw must invalidate the entire surface.
    let trace = [
        (None, Some([0, 0, 24, 12])),
        (None, Some([2, 1, 5, 3])),
        (Some(1), Some([14, 7, 5, 3])),
        (Some(0), None),
        (Some(1), Some([0, 0, 24, 12])),
    ];
    for (i, (release, damage)) in trace.into_iter().enumerate() {
        if let Some(slot) = release { c.send(ids[slot], 0, &[])?; }
        if i != 0 { c.send(callback, 0, &[1])?; }
        let mut actual = vec![];
        callback = 0;
        loop {
            let e = Event::read(&mut c)?;
            if e.id != surface { continue; }
            match e.op {
                1 => ids.push(e.arg(0)?),
                3 => callback = e.arg(0)?,
                9 => actual.push(e.words),
                6 => break,
                _ => unreachable!(),
            }
        }
        assert_ne!(callback, 0);
        assert_eq!(actual, damage.as_slice());
        if i < 2 {
            assert!(buffers.insert(ids[i], (c.files.pop_front().unwrap(), vec![])).is_none());
        }
        let mut expected = vec![0; 24 * 12 * 4];
        inuit_soft::paint(&scene(i), MASKS, &[], &mut inuit_soft::Target { width: 24, height: 12, stride: 96, pixels: &mut expected });
        buffers.get_mut(&ids[i]).unwrap().1 = expected;
        for (file, image) in buffers.values() {
            let mut pixels = vec![0; image.len()];
            file.read_exact_at(&mut pixels, 0)?;
            assert_eq!(&pixels, image, "frame {i}");
        }
    }
    assert_eq!(ids, [ids[0], ids[1], ids[1], ids[0], ids[1]]);
    c.send(top, 1, &[])?;
    client.join().unwrap()
}

#[test]
fn narrow_repair_preserves_other_bytes_and_survives_a_failed_write() -> io::Result<()> {
    let mut buffer = Buffer { file: File::open("/dev/null")?, id: 1, size: (5, 4), repair: [1, 1, 3, 3] };
    let pixels = [42; 80];
    assert!(buffer.update(&pixels).is_err()); // read-only descriptor
    buffer.file = map_file(&[0; 80])?;
    buffer.update(&pixels)?;
    buffer.update(&[99; 80])?; // nothing pending
    let mut bytes = [0; 80];
    buffer.file.read_exact_at(&mut bytes, 0)?;
    let mut expected = [0; 80];
    expected[24..32].fill(42);
    expected[44..52].fill(42);
    assert_eq!(bytes, expected);
    Ok(())
}
