use rune::{AppSpec, Color, Cx, El, col, el, row, text};

#[derive(Default)]
struct Tally(u32);

fn view(tally: &Tally, _: &mut Cx<Tally>) -> El {
    let ink = Color::srgb_u8(28, 46, 50);
    let paper = Color::srgb_u8(250, 248, 239);
    let mut actions = row().gap(12.0);
    for (key, label, step) in [("one", "Add one", 1), ("pair", "Add pair", 2)] {
        actions = actions.child(
            el().key(key)
                .size(108.0, 44.0)
                .radius(8.0)
                .fill(ink)
                .center()
                .on_press(move |s: &mut Tally| s.0 += step)
                .child(text(label).color(paper)),
        );
    }
    col()
        .w_full()
        .h_full()
        .center()
        .gap(20.0)
        .fill(paper)
        .child(
            text(format!("Swifts counted: {}", tally.0))
                .key("count")
                .font(rune::TextStyle::new(20.0, 600.0))
                .color(ink),
        )
        .child(actions)
}

fn main() {
    rune::run(AppSpec {
        scenes: &[("dawn", |s: &mut Tally| s.0 = 12)],
        ..AppSpec::new("Swift watch", (360.0, 180.0), Tally::default, view)
    });
}

#[test]
fn tally_by_key() {
    let env = rune::Env {
        scale: 2.0,
        system_dark: false,
    };
    let mut rt = rune::Runtime::new(Tally::default(), view, (360.0, 180.0), env);
    rt.frame(0.0);
    let (left, y) = rt.find("one").unwrap();
    let (right, _) = rt.find("pair").unwrap();
    assert!((right - left - 120.0).abs() < 0.01);
    rt.pointer_down(left, y);
    rt.pointer_up(right, y);
    rt.frame(1.0 / 60.0);
    assert_eq!(rt.state.0, 0);
    for (key, expected) in [("pair", 2), ("one", 3)] {
        let (x, y) = rt.find(key).unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.0, expected);
    }
}
