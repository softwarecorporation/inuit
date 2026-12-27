//! X11 client for examples/bench-selection/run.py. Each line advances one frame.

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("The selection benchmark needs Linux and Xvfb");
}

#[cfg(target_os = "linux")]
fn main() -> Result<(), String> {
    use inuit::{Host, Input, ScreenFrames};
    use inuit_window::{Frames, Options};
    use std::cell::Cell;

    // A deterministic colour sequence, independent of selection.
    fn data(selected: Option<usize>) -> Vec<u8> {
        let mut seed = 1u32;
        let items: Vec<_> = (0..320)
            .map(|id| {
                let red = seed & 1 != 0;
                seed = (seed >> 1) | (((seed ^ (seed >> 4)) & 1) << 8);
                serde_json::json!({"id": id, "selected": selected == Some(id), "red": red})
            })
            .collect();
        serde_json::to_vec(&serde_json::json!({"items": items})).unwrap()
    }

    thread_local! { static CLICK: Cell<Option<usize>> = const { Cell::new(None) }; }
    struct List {
        screen: ScreenFrames,
        selected: Option<usize>,
        ready: bool,
    }
    impl Frames for List {
        fn needs_frame(&self) -> bool {
            true
        }

        fn frame(
            &mut self,
            w: f32,
            h: f32,
            _: f32,
            _: &[Input],
            draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
        ) -> Result<(), String> {
            assert_eq!((w, h), (780., 1688.));
            // Entry here follows the previous X11 flush, not presentation.
            if self.ready {
                println!("{}", serde_json::to_string(&CLICK.take()).unwrap());
                let mut line = String::new();
                if std::io::stdin().read_line(&mut line).unwrap() == 0 {
                    std::process::exit(0);
                }
                let (x, y) = serde_json::from_str(&line).unwrap();
                let tap = [
                    Input::Hover(Some((x, y))),
                    Input::PressDown(x, y),
                    Input::PressUp(x, y),
                ];
                self.screen.show(&tap, 390., 844., 2., &mut |_| {})?;
                let id = CLICK.get().expect("missing click");
                self.selected = (self.selected != Some(id)).then_some(id);
                assert!(self.screen.handle().set_data(&data(self.selected))?);
            }
            self.ready = true;
            self.screen.frame(390., 844., 2., &[], draw)
        }
    }

    assert!(inuit_inaug::binding().is_some());
    let host = Host::new(
        include_bytes!("../../../examples/fonts/Geist[wght].ttf").to_vec(),
        0,
    )?;
    let template = include_str!("../../../examples/bench-selection/list.inui");
    let screen = ScreenFrames::new(host, template, &data(None))?.on_event(|line| {
        let message: serde_json::Value = serde_json::from_str(line).unwrap();
        let event = message["event"].as_str().expect("missing event");
        let id = event.strip_prefix("toggle:").unwrap().parse().unwrap();
        assert!(CLICK.replace(Some(id)).is_none(), "duplicate click");
    });
    let options = Options {
        size: (780., 1688.),
        title: "Selection".into(),
    };
    inuit_window::show(
        options,
        Box::new(List {
            screen,
            selected: None,
            ready: false,
        }),
    )
}
