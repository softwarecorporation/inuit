use rune::{AppSpec, Color, Cx, El, Key, KeyEvent, ScrollSpec, Tx, col, row, text};

const STOPS: [&str; 7] = [
    "Jetty",
    "Dunes",
    "Salt pans",
    "Orchard",
    "Mill",
    "Quarry",
    "Summit",
];

fn view(stop: &usize, _: &mut Cx<usize>) -> El {
    let ink = Color::srgb_u8(25, 48, 55);
    let paper = Color::srgb_u8(251, 249, 242);
    let stops = col()
        .w_full()
        .children(STOPS.iter().enumerate().map(|(i, name)| {
            row()
                .key(*name)
                .w_full()
                .h(40.)
                .center()
                .fill(if i == *stop {
                    Color::srgb_u8(248, 191, 99)
                } else {
                    paper
                })
                .on_press(move |s: &mut usize| *s = i)
                .child(text(*name).color(ink))
        }));
    col()
        .w_full()
        .h_full()
        .fill(ink)
        .child(
            row()
                .w_full()
                .h(40.)
                .center()
                .child(text(format!("Stop: {}", STOPS[*stop])).color(paper)),
        )
        .child(
            col()
                .key("route")
                .w_full()
                .h(120.)
                .scroll(ScrollSpec::default())
                .child(stops),
        )
        .child(
            row()
                .w_full()
                .h(40.)
                .center()
                .child(text("Home resets the selection").color(paper)),
        )
}

fn home(stop: &mut usize, event: &KeyEvent, _: &mut Tx) -> bool {
    if event.key != Key::Home {
        return false;
    }
    *stop = 0;
    true
}

fn main() {
    rune::run(AppSpec {
        on_key: Some(home),
        ..AppSpec::new("Stations", (240., 200.), || 0, view)
    });
}

#[test]
fn wheel_and_pick() {
    let mut rt = rune::Runtime::new(0, view, (240., 200.), rune::Env::new(false, 2.));
    rt.on_key = Some(home);
    rt.frame(0.);
    for (dy, name) in [
        (-80., "Salt pans"),
        (-400., "Mill"),
        (40., "Orchard"),
        (400., "Jetty"),
    ] {
        rt.wheel(100., 60., dy);
        rt.frame(1. / 60.);
        assert_eq!(rt.find(name).unwrap().1, 60.);
        rt.pointer_down(100., 60.);
        rt.pointer_up(100., 60.);
        rt.frame(1. / 60.);
        assert_eq!(STOPS[rt.state], name);
    }
    // Drift just above the viewport during one wheel run, then let it expire.
    rt.wheel(100., 41., -32.);
    rt.frame(1. / 60.);
    rt.wheel(100., 39., -8.);
    rt.frame(1. / 60.);
    assert_eq!(rt.find("Dunes").unwrap().1, 60.);
    for _ in 0..31 {
        rt.frame(1. / 60.);
    }
    rt.wheel(100., 39., -8.);
    rt.frame(1. / 60.);
    assert_eq!(rt.find("Dunes").unwrap().1, 60.);
    rt.click("Dunes");
    assert_eq!(rt.state, 1);
    rt.key(Key::Home.into());
    rt.frame(0.);
    assert_eq!(rt.state, 0);
    assert_eq!(rt.find("Dunes").unwrap().1, 60.);
}
