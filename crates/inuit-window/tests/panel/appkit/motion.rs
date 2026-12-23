//! A real display link and drawable. A failed return to the origin must
//! leave the button at the far end for the next press.
use super::*;
use inuit_core::{math::Rect, read_view_ir, scratch::Scratch};
use inuit_layout::{layout, motion::{Slot, Spring, Store, Translation}};
use inuit_text::{Face, ScratchMasks, SingleFace};
use inuit_window::FrameTime;
use objc2_foundation::{NSDate, NSDefaultRunLoopMode};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Trace {
    requested: Vec<(FrameTime, Rect)>,
    displayed: Vec<(FrameTime, f64, Rect)>,
    rejected: Vec<u64>,
    hits: Vec<bool>,
}

struct Button {
    trace: Rc<RefCell<Trace>>,
    slots: [Slot; 2],
    time: Option<FrameTime>,
    running: bool,
}

impl inuit_scene::ImageSource for Button {
    fn image(&mut self, _: &str) -> Option<(u32, u32, u32)> { None }
}

impl Frames for Button {
    fn needs_frame(&self) -> bool { self.running }

    fn frame_time(&mut self, time: FrameTime) { self.time = Some(time); }

    fn presentation(&mut self, time: FrameTime, displayed: Option<f64>) {
        let mut trace = self.trace.borrow_mut();
        let Some(at) = displayed else { trace.rejected.push(time.id); return };
        let &(_, rect) = trace.requested.iter().find(|(t, _)| *t == time).unwrap();
        trace.displayed.push((time, at, rect));
    }

    fn frame(&mut self, w: f32, h: f32, scale: f32, input: &[Input], draw: &mut dyn FnMut(Source<'_>)) -> Result<(), String> {
        let time = self.time.take().unwrap();
        let mut store = Store::new(&mut self.slots);
        if self.trace.borrow().requested.is_empty() {
            store.set_target(0, 96., Spring::duration(0.4, 0.).unwrap(), time.now).unwrap();
        }
        for event in input {
            if let Input::PressDown(x, y) = *event {
                let mut trace = self.trace.borrow_mut();
                let hit = trace.displayed.last().is_some_and(|(_, _, rect)| rect.contains(x, y));
                trace.hits.push(hit);
                store.set_target(0, 0., Spring::duration(0., 0.).unwrap(), time.now).unwrap();
            }
        }
        let mut bytes = [0; 65536];
        let mut arena = Scratch::new(&mut bytes);
        let ir = br##"{"version":7,"root":[{"kind":"button","label":"","onClick":"pick","style":{"id":"go","width":24,"height":24,"padding":0,"backgroundColor":"#cc3322"}}]}"##;
        let screen = read_view_ir(ir, None, 1., &mut arena).unwrap();
        let font = Face::new(include_bytes!("../../../../../examples/fonts/Geist-Regular.ttf"), 0, 400).unwrap();
        let base = layout(&screen, w * scale, h * scale, &mut SingleFace(&font), &mut arena).unwrap();
        let go = Translation { path: "screen/go", x: 0, y: 1 };
        let (frame, running) = time.motion(&screen, &base, &store, &[go], &mut arena).unwrap();
        self.running = running;
        self.trace.borrow_mut().requested.push((time, frame.nodes[1].rect));
        let mut masks = ScratchMasks::new(&font, &mut arena).unwrap();
        let mut records = [DrawRecord::end(); 16];
        let n = inuit_scene::build(&screen, &frame, &mut masks, self, &mut arena, &mut records).unwrap();
        draw(Source { records: &records[..n], masks: masks.pages(), pictures: &[], marks: &[] });
        Ok(())
    }
}

fn until(done: impl Fn() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < Duration::from_secs(5), "no drawable confirmation");
        objc2::rc::autoreleasepool(|_| {
            let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
            let deadline = NSDate::dateWithTimeIntervalSinceNow(0.01);
            if let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(
                objc2_app_kit::NSEventMask::Any, Some(&deadline), unsafe { NSDefaultRunLoopMode }, true,
            ) {
                app.sendEvent(&event);
            }
            app.updateWindows();
        });
    }
}

// Replay measured and skipped times independently of display hardware.
fn replay() {
    let trace = Rc::new(RefCell::new(Trace::default()));
    let mut button = Button { trace: trace.clone(), slots: [Slot::default(); 2], time: None, running: false };
    let mut last = 0.;
    for (id, actual) in [(1, 0.), (2, 2.1), (3, 0.), (4, 4.1), (5, 0.)] {
        let now = id as f64;
        let time = FrameTime { id, now, target: now + 0.01 };
        button.frame_time(time);
        let press = [Input::PressDown(108., 12.)];
        button.frame(200., 100., 1., if id > 2 { &press } else { &[] }, &mut |_| {}).unwrap();
        let at = inuit_inaug::clock_confirm(now, last, actual);
        button.presentation(time, at);
        last = at.unwrap_or(last);
    }
    assert_eq!(trace.borrow().hits, [true, true, false]);
}

fn check_motion(log: &Trace) {
    let start = log.requested[0].0.now;
    for (time, rect) in &log.requested {
        assert!(time.target >= time.now);
        if time.target >= start + 0.4 {
            assert_eq!(rect.x, 96.);
        } else {
            let u = 40. * (time.target - start);
            let expected = 96. * (1. - (1. + u) * (-u).exp());
            assert!((rect.x as f64 - expected).abs() < 0.0001, "{time:?}: {} vs {expected}", rect.x);
        }
    }
}

// The first prediction expired. The next tick can arrive during the spring
// or after the entire animation, even on a display with a fast refresh rate.
fn replay_predictions() {
    for (now, prediction) in [(10.05, 10.10), (10.5, 10.51)] {
        let trace = Rc::new(RefCell::new(Trace::default()));
        let mut button = Button { trace: trace.clone(), slots: [Slot::default(); 2], time: None, running: false };
        for (id, now, predicted) in [(1, 10., 9.99), (2, now, prediction)] {
            button.frame_time(FrameTime { id, now, target: inuit_inaug::clock_target(now, predicted) });
            button.frame(200., 100., 1., &[], &mut |_| {}).unwrap();
        }
        let log = trace.borrow();
        assert_eq!(log.requested[0].1.x, 0.);
        assert_eq!(log.requested[1].0.target, prediction);
        assert_eq!(button.running, prediction < 10.4);
        check_motion(&log);
    }
}

pub(super) fn run(window: &NSPanel, parent: &NSView, frame: NSRect) {
    replay();
    replay_predictions();
    if !objc2::available!(macos = 14.0) { return; }
    let app = NSApplication::sharedApplication(MainThreadMarker::new().unwrap());
    app.setActivationPolicy(objc2_app_kit::NSApplicationActivationPolicy::Regular);
    app.finishLaunching();
    app.activate();
    let trace = Rc::new(RefCell::new(Trace::default()));
    let button = Button { trace: trace.clone(), slots: [Slot::default(); 2], time: None, running: false };
    let attached = attach(parent, frame, Box::new(button)).unwrap();
    window.center();
    window.setHidesOnDeactivate(false);
    window.orderFrontRegardless();
    window.display();
    until(|| trace.borrow().requested.last().is_some_and(|(_, r)| r.x == 96.));
    {
        let log = trace.borrow();
        check_motion(&log);
        assert!(log.displayed.windows(2).all(|p| p[0].1 < p[1].1));
        let predicted = log.requested.iter().filter(|(t, _)| t.target > t.now).count();
        println!("{} requests; {predicted} future targets", log.requested.len());
    }
    assert!(!attached.draw(), "the final spring sample stops the loop");
    // Virtual displays can report only zeros. Require positive feedback on
    // a real display without ever substituting a submission timestamp.
    let confirm = std::env::var_os("INUIT_REQUIRE_PRESENTED_TIME").is_some()
        || !trace.borrow().displayed.is_empty();
    if confirm {
        until(|| trace.borrow().displayed.last().is_some_and(|(_, _, r)| r.x == 96.));
    }
    let scale = window.backingScaleFactor();
    let press = mouse(window, NSEventType::LeftMouseDown, frame.origin.x + 108. / scale,
        frame.origin.y + frame.size.height - 12. / scale);
    attached.fail_next_presentation("reject the return frame");
    attached.handle(&press);
    assert!(!attached.draw());
    assert_eq!(trace.borrow().requested.last().unwrap().1.x, 0.);
    assert_eq!(trace.borrow().rejected.last().copied(), Some(trace.borrow().requested.last().unwrap().0.id));
    attached.handle(&press);
    assert!(attached.draw());
    assert!(trace.borrow().displayed.last().is_none_or(|(_, _, r)| r.x != 0.), "submission is not display");
    if confirm {
        assert_eq!(trace.borrow().hits, [true, true]);
        until(|| trace.borrow().displayed.last().unwrap().2.x == 0.);
        attached.handle(&press);
        assert!(attached.draw());
        assert_eq!(trace.borrow().hits, [true, true, false]);
    } else {
        println!("No positive Metal timestamp during animation; real display hit check skipped");
    }
    attached.detach();
    window.orderOut(None);
}
