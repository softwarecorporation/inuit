//! A native program lending declarations and callbacks to inaug/input/handler.in.
//! No Rust implementation of dispatch: the off build has no bridge to test.
#![cfg(inauguration_handler)]

use inuit::{Frame, Host, Input, ScreenFrames, software, tree_json};
use serde::Serialize;
use std::ffi::c_void;

const GENERAL: &str = include_str!("../../../examples/settings/general.inui");
type Ticket = [usize; 3];
type State = [usize; 4];
type Table = [usize; 4];

unsafe extern "C" {
    #[link_name = "inuit-handler-begin"]
    fn begin(state: &mut State) -> isize;
    #[link_name = "inuit-handler-bind"]
    fn bind(state: &mut State, table: &Table, events: *mut [usize; 2], count: usize) -> isize;
    #[link_name = "inuit-handler-resolve"]
    fn resolve(state: &mut State, rows: *const [usize; 2], hit: isize, ticket: &mut Ticket) -> isize;
    #[link_name = "inuit-handler-dispatch"]
    fn dispatch(state: &mut State, table: &Table, ticket: &Ticket, model: *mut c_void) -> isize;
}

#[derive(Serialize)]
struct Choice {
    label: &'static str,
    event: &'static str,
    selected: bool,
}

#[derive(Serialize)]
struct Settings {
    launch_at_login: bool,
    show_recent_apps: bool,
    compact_mode: bool,
    positions: [Choice; 3],
    #[serde(skip)]
    calls: Vec<String>,
}

// Only the program supplies code addresses. The bridge passes one borrowed
// span to a text callback, never an event string to be split or evaluated.
unsafe extern "C" fn toggle(model: &mut Settings, span: &[usize; 2]) -> isize {
    // SAFETY: the bindings below lend static strings for the whole call.
    let text = unsafe { std::slice::from_raw_parts(span[0] as *const u8, span[1]) };
    let value = match text {
        b"launch_at_login" => &mut model.launch_at_login,
        b"show_recent_apps" => &mut model.show_recent_apps,
        b"compact_mode" => &mut model.compact_mode,
        _ => return -5,
    };
    *value = !*value;
    model.calls.push(String::from_utf8_lossy(text).into_owned());
    0
}

unsafe extern "C" fn select(model: &mut Settings, span: &[usize; 2]) -> isize {
    // SAFETY: each position binding lends its static label.
    let label = unsafe { std::slice::from_raw_parts(span[0] as *const u8, span[1]) };
    for choice in &mut model.positions {
        choice.selected = choice.label.as_bytes() == label;
    }
    0
}

fn host() -> Host {
    Host::new(include_bytes!("../../../examples/fonts/Geist[wght].ttf").to_vec(), 0).unwrap()
}

fn snapshot(frame: &Frame<'_>) -> (Vec<u8>, serde_json::Value) {
    (software(frame), tree_json(frame))
}

struct Program {
    model: Settings,
    screen: ScreenFrames,
    state: State,
    bindings: [[usize; 6]; 6],
    exports: [[usize; 4]; 2],
}

fn binding(event: &'static str, name: &'static str, arg: Option<&'static str>) -> [usize; 6] {
    let [text, len] = arg.map_or([0, 0], |s| [s.as_ptr() as usize, s.len()]);
    [event.as_ptr() as usize, event.len(), name.as_ptr() as usize, name.len(), text, len]
}

impl Program {
    fn new(id: usize, source: &str) -> Self {
        let model = Settings {
            launch_at_login: false,
            show_recent_apps: true,
            compact_mode: false,
            calls: vec![],
            positions: [
                Choice { label: "Top", selected: false, event: "position:top" },
                Choice { label: "Center", selected: true, event: "position:center" },
                Choice { label: "Bottom", selected: false, event: "position:bottom" },
            ],
        };
        let screen = ScreenFrames::new(host(), source, &serde_json::to_vec(&model).unwrap()).unwrap();
        Self {
            model,
            screen,
            state: [id, 0, 0, 0],
            bindings: [
                binding("toggle:launch_at_login", "toggle", Some("launch_at_login")),
                binding("toggle:show_recent_apps", "toggle", Some("show_recent_apps")),
                binding("toggle:compact_mode", "toggle", Some("compact_mode")),
                binding("position:top", "select", Some("Top")),
                binding("position:center", "select", Some("Center")),
                binding("position:bottom", "select", Some("Bottom")),
            ],
            exports: [
                [b"select".as_ptr() as usize, 6, 1, select as *const () as usize],
                [b"toggle".as_ptr() as usize, 6, 1, toggle as *const () as usize],
            ],
        }
    }

    fn table(&self) -> Table {
        [self.bindings.as_ptr() as usize, self.bindings.len(), self.exports.as_ptr() as usize, self.exports.len()]
    }

    fn show(&mut self, point: Option<[f32; 2]>, mut draw: impl FnMut(&Frame<'_>)) -> Result<Option<Ticket>, isize> {
        // SAFETY: the four state words belong to this program alone.
        let status = unsafe { begin(&mut self.state) };
        if status != 0 {
            return Err(status);
        }
        self.screen.handle().set_data(&serde_json::to_vec(&self.model).unwrap()).unwrap();
        let table = self.table();
        let mut result = Ok(None);
        let input = point.map(|[x, y]| Input::Tap(x, y));
        self.screen
            .show(input.as_slice(), 460., 420., 1., &mut |frame| {
                let mut rows: Vec<_> =
                    frame.screen.nodes.iter().map(|n| [n.event.as_ptr() as usize, n.event.len()]).collect();
                // SAFETY: the frame owns the event text; bind replaces only the lent pairs.
                let status = unsafe { bind(&mut self.state, &table, rows.as_mut_ptr(), rows.len()) };
                if status != 0 {
                    result = Err(status);
                    return;
                }
                let hit = point.and_then(|[x, y]| frame.hit(x, y)).and_then(|i| frame.screen.pressable(i));
                let mut ticket = [0; 3];
                // SAFETY: these are the unchanged bound rows of this frame.
                let code = unsafe {
                    resolve(&mut self.state, rows.as_ptr(), hit.map_or(-1, |i| i as isize), &mut ticket)
                };
                result = match code {
                    0 => Ok(None),
                    1 => Ok(Some(ticket)),
                    error => Err(error),
                };
                if result.is_ok() {
                    draw(frame);
                }
            })
            .unwrap();
        result
    }

    fn call(&mut self, ticket: &Ticket) -> isize {
        let table = self.table();
        // SAFETY: each address in the unchanged export table has the declared C signature.
        unsafe { dispatch(&mut self.state, &table, ticket, (&raw mut self.model).cast()) }
    }
}

#[test]
fn general_dispatches_once_then_replays_the_changed_model() {
    let reference = |data: &[u8]| {
        let mut screen = ScreenFrames::new(host(), GENERAL, data).unwrap();
        let mut image = None;
        screen.show(&[], 460., 420., 1., &mut |frame| image = Some(snapshot(frame))).unwrap();
        image.unwrap()
    };
    let off = reference(include_bytes!("../../../examples/settings/default.json"));
    let on = reference(include_bytes!("../../../examples/settings/launch-at-login-on.json"));
    assert!(off.0 != on.0);
    let mut app = Program::new(1, GENERAL);
    app.screen = app.screen.on_event(|line| {
        assert_eq!(line, r#"{"event":"toggle:launch_at_login","key":"launch-at-login","path":"screen/#0/launch-at-login","type":"event"}"#);
    });
    let mut point = [0.; 2];
    app.show(None, |frame| {
        assert!(snapshot(frame) == off);
        point = frame.key_center("launch-at-login").unwrap();
    })
    .unwrap();
    for expected in [&on, &off] {
        let ticket = app.show(Some(point), |_| {}).unwrap().unwrap();
        assert_eq!(app.call(&ticket), 0);
        assert_eq!(app.call(&ticket), -4);
        app.show(None, |frame| assert!(snapshot(frame) == *expected)).unwrap();
    }
    assert_eq!(app.model.calls, ["launch_at_login", "launch_at_login"]);
    assert!(!app.model.launch_at_login);

    // A repeated row selects a different export and a different literal.
    let mut app = Program::new(7, GENERAL);
    app.show(None, |frame| {
        let i = frame.screen.nodes.iter().position(|n| n.event == "position:bottom").unwrap();
        let r = frame.layout.nodes[i].rect;
        point = [r.x + r.w / 2., r.y + r.h / 2.];
    })
    .unwrap();
    let ticket = app.show(Some(point), |_| {}).unwrap().unwrap();
    assert_eq!(app.call(&ticket), 0);
    let bottom = reference(include_bytes!("../../../examples/settings/position-bottom.json"));
    app.show(None, |frame| assert!(snapshot(frame) == bottom)).unwrap();
    assert!(app.model.calls.is_empty());
}

#[test]
fn rejected_declarations_never_reach_the_painter_or_publish_a_ticket() {
    for (bad, error) in [
        (binding("toggle:compact_mode", "togglE", Some("x")), -1),
        (binding("toggle:compact_mode", "toggle", None), -3),
        (binding("toggle:launch_at_login", "toggle", Some("x")), -2),
    ] {
        let mut app = Program::new(2, GENERAL);
        app.bindings[2] = bad;
        assert_eq!(app.show(Some([48., 88.]), |_| panic!("unvalidated frame")), Err(error));
        assert_eq!(app.call(&[2, 1, 1]), -4);
        assert!(app.model.calls.is_empty());
    }
}

#[test]
fn newer_frames_retire_old_calls_and_foreign_tickets_do_not_consume_local_ones() {
    let mut a = Program::new(3, GENERAL);
    let mut b = Program::new(4, GENERAL);
    let tap = |app: &mut Program| app.show(Some([48., 88.]), |_| {}).unwrap().unwrap();
    let old = tap(&mut a);
    let other = tap(&mut b);
    assert_eq!(a.call(&other), -4);
    assert_eq!(a.call(&old), 0);
    let old = tap(&mut a);
    let live = tap(&mut a);
    assert_eq!(a.call(&old), -4);
    assert_eq!(a.call(&live), 0);
    assert_eq!(a.model.calls, ["launch_at_login", "launch_at_login"]);
    b.model.positions[2].event = "position:bottom:extra";
    assert_eq!(b.show(None, |_| panic!("unknown event")), Err(-1));
    assert_eq!(b.call(&other), -4);
    let disabled = GENERAL.replace("#launch-at-login", "#launch-at-login disabled");
    let mut locked = Program::new(5, &disabled);
    assert_eq!(locked.show(Some([48., 88.]), |_| {}), Ok(None));
    a.state[1] = isize::MAX as usize - 1;
    let last = tap(&mut a);
    assert_eq!(a.show(None, |_| panic!("generation wrapped")), Err(-4));
    assert_eq!(a.state[1], isize::MAX as usize);
    assert_eq!(a.show(None, |_| panic!("generation recycled")), Err(-4));
    assert_eq!(a.call(&last), -4);
}

#[test]
fn native_click_rejects_a_different_live_binding_and_cannot_be_replayed() {
    extern "C" fn left(counts: &mut [usize; 2]) -> isize {
        counts[0] += 1;
        0
    }
    extern "C" fn right(counts: &mut [usize; 2]) -> isize {
        counts[1] += 1;
        0
    }
    let bindings = [binding("a", "left", None), binding("b", "right", None)];
    let exports = [
        [b"right".as_ptr() as usize, 5, 0, right as *const () as usize],
        [b"left".as_ptr() as usize, 4, 0, left as *const () as usize],
    ];
    let table = [bindings.as_ptr() as usize, bindings.len(), exports.as_ptr() as usize, exports.len()];
    let mut state = [8, 0, 0, 0];
    let mut counts = [0usize; 2];
    let model = (&raw mut counts).cast();
    // SAFETY: the tables and counts outlive dispatch. Only bind borrows event text.
    unsafe {
        assert_eq!(begin(&mut state), 0);
        let mut rows = [[0; 2]; 2];
        {
            let events = String::from("ba");
            rows[0] = [events.as_ptr() as usize, 1];
            rows[1] = [events.as_ptr().add(1) as usize, 1];
            assert_eq!(bind(&mut state, &table, rows.as_mut_ptr(), rows.len()), 0);
        }
        let mut ticket = [0; 3];
        assert_eq!(resolve(&mut state, rows.as_ptr(), 0, &mut ticket), 1);
        let wrong = [ticket[0], ticket[1], rows[1][0]];
        assert_eq!(dispatch(&mut state, &table, &wrong, model), -4);
        assert_eq!(counts, [0, 0]);
        assert_eq!(dispatch(&mut state, &table, &ticket, model), 0);
        assert_eq!(dispatch(&mut state, &table, &ticket, model), -4);
        assert_eq!(resolve(&mut state, rows.as_ptr(), 0, &mut ticket), -4);
        assert_eq!(counts, [0, 1]);

        for hit in [-2, 1, isize::MAX] {
            assert_eq!(begin(&mut state), 0);
            let mut single = [[b"a".as_ptr() as usize, 1]];
            assert_eq!(bind(&mut state, &table, single.as_mut_ptr(), single.len()), 0);
            assert_eq!(resolve(&mut state, single.as_ptr(), hit, &mut ticket), -1);
            assert_eq!(dispatch(&mut state, &table, &ticket, model), -4);
        }
        assert_eq!(counts, [0, 1]);
    }
}

#[test]
fn no_argument_callback_failure_also_consumes_the_ticket() {
    extern "C" fn attempt(model: &mut Settings) -> isize {
        model.calls.push("attempt".into());
        -9
    }
    let mut app = Program::new(6, "button #try @click=\"retry\" w-12 h-12");
    app.bindings[0] = binding("retry", "attempt", None);
    app.exports[1] = [b"attempt".as_ptr() as usize, 7, 0, attempt as *const () as usize];
    let ticket = app.show(Some([12., 12.]), |_| {}).unwrap().unwrap();
    assert_eq!(app.call(&ticket), -9);
    assert_eq!(app.call(&ticket), -4);
    assert_eq!(app.model.calls, ["attempt"]);
}
