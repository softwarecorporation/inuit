use super::{AppSpec, Cx, Env, PhantomData, Press, Value, View, json};
use inuit::{Frame, Host, Input};
use std::fs;

pub struct Runtime<S> {
    pub state: S,
    view: View<S>,
    cx: Cx<S>,
    viewport: (f32, f32),
    host: Host,
    ir: Vec<u8>,
    handlers: Vec<Press>,
    centers: Vec<(String, (f32, f32))>,
    down: Option<usize>,
    queued: Vec<usize>,
}

impl<S: 'static> Runtime<S> {
    pub fn new(state: S, view: View<S>, viewport: (f32, f32), env: Env) -> Self {
        let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
        Self {
            state,
            view,
            viewport,
            cx: Cx {
                env,
                state: PhantomData,
            },
            host: Host::from_font(font, 0).expect("cannot load Geist"),
            ir: vec![],
            handlers: vec![],
            centers: vec![],
            down: None,
            queued: vec![],
        }
    }

    pub fn find(&self, key: &str) -> Option<(f32, f32)> {
        self.centers
            .iter()
            .find(|(name, _)| name == key)
            .map(|(_, xy)| *xy)
    }

    fn draw(&mut self) -> Result<Frame<'_>, String> {
        self.host
            .frame(
                &self.ir,
                b"{}",
                self.viewport.0,
                self.viewport.1,
                self.cx.env.scale,
            )
            .map_err(|error| error.to_string())
    }

    fn target(&mut self, x: f32, y: f32) -> Option<usize> {
        if self.ir.is_empty() {
            return None;
        }
        let frame = self.draw().expect("cannot lay out Rune view");
        let scale = frame.screen.scale;
        let hit = frame.hit(x * scale, y * scale)?;
        let index = frame.screen.pressable(hit)?;
        frame.screen.node(index)?.event.parse().ok()
    }

    pub fn pointer_down(&mut self, x: f32, y: f32) {
        self.down = self.target(x, y);
    }

    pub fn pointer_up(&mut self, x: f32, y: f32) {
        if let Some(index) = self.down.take()
            && self.target(x, y) == Some(index)
        {
            self.queued.push(index);
        }
    }

    pub fn frame(&mut self, _dt: f64) -> bool {
        if !self.ir.is_empty() && self.queued.is_empty() {
            return false;
        }
        for index in self.queued.drain(..) {
            self.handlers[index](&mut self.state);
        }
        // Handler indices are local to one view. Never release an old press onto a new tree.
        self.down = None;
        self.handlers.clear();
        let root = (self.view)(&self.state, &mut self.cx).lower(&mut self.handlers);
        self.ir = json!({"version":7, "root":[root]}).to_string().into_bytes();
        let frame = self.draw().expect("cannot lay out Rune view");
        let scale = frame.screen.scale;
        self.centers = frame
            .screen
            .nodes
            .iter()
            .zip(frame.layout.nodes.iter())
            .map(|(node, layout)| {
                let r = layout.rect;
                (
                    node.key.to_owned(),
                    ((r.x + r.w / 2.) / scale, (r.y + r.h / 2.) / scale),
                )
            })
            .collect();
        true
    }

    pub fn click(&mut self, key: &str) {
        self.frame(0.0);
        let (x, y) = self
            .find(key)
            .unwrap_or_else(|| panic!("no Rune element named {key}"));
        self.pointer_down(x, y);
        self.pointer_up(x, y);
        self.frame(0.0);
    }
}

impl<S: 'static> inuit_window::Frames for Runtime<S> {
    fn frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        if self.viewport != (width, height) || self.cx.env.scale != scale {
            self.viewport = (width, height);
            self.cx.env.scale = scale;
            self.ir.clear();
        }
        self.frame(0.0);
        for event in input {
            match *event {
                Input::PressDown(x, y) => self.pointer_down(x / scale, y / scale),
                Input::PressUp(x, y) => self.pointer_up(x / scale, y / scale),
                Input::Tap(x, y) => {
                    self.pointer_down(x / scale, y / scale);
                    self.pointer_up(x / scale, y / scale);
                }
                _ => continue,
            }
            self.frame(0.0);
        }
        let frame = self.draw()?;
        draw(inuit_gpu::Source {
            records: frame.records,
            masks: &frame.pages,
            pictures: &frame.images,
            marks: &frame.marks,
        });
        Ok(())
    }
}

pub fn run<S: 'static>(spec: AppSpec<S>) {
    let mut args = std::env::args().skip(1);
    let mut scale = 2.0;
    let (mut snap, mut tree, mut script) = (None, None, None);
    let mut state = (spec.init)();
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .unwrap_or_else(|| panic!("missing value for {flag}"));
        match flag.as_str() {
            "--snap" => snap = Some(value),
            "--tree" => tree = Some(value),
            "--script" => script = Some(value),
            "--scale" => scale = value.parse().expect("invalid scale"),
            "--scene" => {
                let (_, set) = spec
                    .scenes
                    .iter()
                    .find(|(name, _)| *name == value)
                    .unwrap_or_else(|| panic!("unknown scene {value}"));
                set(&mut state);
            }
            _ => panic!("unsupported Rune option: {flag}"),
        }
    }
    let mut rt = Runtime::new(state, spec.view, spec.size, Env::new(false, scale));
    if snap.is_none() && tree.is_none() && script.is_none() {
        let options = inuit_window::Options {
            size: spec.size,
            title: spec.title.into_owned(),
        };
        return inuit_window::show(options, Box::new(rt)).expect("cannot open Rune window");
    }
    rt.frame(0.0);
    if let Some(path) = script {
        let steps: Vec<Value> =
            serde_json::from_slice(&fs::read(path).expect("cannot read script"))
                .expect("expected a Rune script array");
        for step in steps {
            match step["type"].as_str() {
                Some("tap" | "click") => rt.click(step["key"].as_str().expect("expected a key")),
                _ => panic!("only keyed taps and clicks are supported"),
            }
        }
    }
    let frame = rt.draw().expect("cannot draw Rune view");
    if let Some(path) = snap {
        inuit::write_png(
            &path,
            frame.layout.width as u32,
            frame.layout.height as u32,
            &inuit::software(&frame),
        )
        .expect("cannot write snapshot");
    }
    if let Some(path) = tree {
        fs::write(path, inuit::tree_json(&frame).to_string()).expect("cannot write tree");
    }
}

#[test]
fn adding_press_handlers_preserves_unstyled_and_square_boxes() {
    use crate::{Color, el, row};
    let mut rt = Runtime::new(
        false,
        |active, _| {
            let mut plain = el().key("plain").size(40., 32.);
            let mut square = el().size(40., 32.).fill(Color::srgb_u8(18, 34, 56));
            if *active {
                plain = plain.on_press(|active: &mut bool| *active = false);
                square = square.on_press(|active: &mut bool| *active = false);
            }
            row()
                .w_full()
                .h_full()
                .fill(Color::srgb_u8(240, 217, 190))
                .child(plain)
                .child(square)
                .child(
                    el().key("enable")
                        .size(40., 32.)
                        .on_press(|active: &mut bool| *active = true),
                )
        },
        (120., 32.),
        Env::new(false, 1.),
    );
    rt.frame(0.);
    let before = inuit::software(&rt.draw().unwrap());
    rt.click("enable");
    assert!(rt.state);
    let after = inuit::software(&rt.draw().unwrap());
    assert!(before == after, "on_press changed the box pixels");
    rt.click("plain");
    assert!(!rt.state);
}
