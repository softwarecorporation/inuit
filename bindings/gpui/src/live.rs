use super::*;
use inuit_window::{Frames, Input};
use std::collections::HashMap;

pub(super) struct Scene {
    pub ir: Vec<u8>,
    pub data: Vec<u8>,
    pub clicks: HashMap<String, Click>,
}

// Give each text leaf a stable binding so Inuit can update the retained screen.
fn bind_text(node: &mut Value, data: &mut serde_json::Map<String, Value>) {
    if node["kind"] == "text" {
        let key = format!("text{}", data.len());
        data.insert(key.clone(), node["content"].take());
        node["content"] = "".into();
        node["bind"] = key.into();
    } else if let Some(children) = node["children"].as_array_mut() {
        for child in children {
            bind_text(child, data);
        }
    }
}

impl<T: Render> Entity<T> {
    pub(super) fn scene(&self, window: &mut Window) -> Result<Scene, String> {
        let mut cx = Context {
            view: Rc::downgrade(&self.0),
            notified: false,
        };
        let AnyElement(mut root, handlers) =
            self.0.borrow_mut().render(window, &mut cx).into_element();
        resolve_rems(&mut root, window.rem_size());
        let style = &mut root["style"];
        if style.get("fontSize").is_none() {
            style["fontSize"] = window.rem_size().0.into();
        }
        // GPUI 0.2.2 TextStyle defaults to phi(), relative to each leaf's font.
        style["lineHeight"] = 1.618_034_f32.into();
        let mut clicks = HashMap::new();
        for (id, handler) in handlers {
            if id.is_empty() || clicks.insert(id, handler).is_some() {
                return Err("each clickable div needs a unique nonempty id".into());
            }
        }
        let mut data = serde_json::Map::new();
        if !clicks.is_empty() {
            bind_text(&mut root, &mut data);
        }
        Ok(Scene {
            ir: serde_json::to_vec(&json!({"version":7,"root":[root]}))
                .map_err(|e| e.to_string())?,
            data: serde_json::to_vec(&data).map_err(|e| e.to_string())?,
            clicks,
        })
    }
}

pub(super) struct Live<T> {
    view: Entity<T>,
    window: Window,
    screen: inuit::ScreenFrames,
    ir: Vec<u8>,
    clicks: HashMap<String, Click>,
    events: Rc<RefCell<Vec<String>>>,
}

impl<T: Render> Live<T> {
    pub fn new(
        host: inuit::Host,
        view: Entity<T>,
        window: Window,
        scene: Scene,
    ) -> Result<Self, String> {
        let events = Rc::new(RefCell::new(Vec::new()));
        let queue = events.clone();
        let screen = inuit::ScreenFrames::from_ir(host, scene.ir.clone(), &scene.data)?.on_event(
            move |line| {
                if let Ok(event) = serde_json::from_str::<Value>(line)
                    && event["type"] == "event"
                    && event["event"] == "click"
                    && let Some(key) = event["key"].as_str()
                {
                    queue.borrow_mut().push(key.to_owned());
                }
            },
        );
        Ok(Self {
            view,
            window,
            screen,
            ir: scene.ir,
            clicks: scene.clicks,
            events,
        })
    }

    fn refresh(&mut self) -> Result<(), String> {
        let scene = self.view.scene(&mut self.window)?;
        if scene.ir != self.ir {
            self.screen.replace_ir(scene.ir.clone(), &scene.data)?;
            self.ir = scene.ir;
        } else {
            self.screen.handle().set_data(&scene.data)?;
        }
        self.clicks = scene.clicks;
        Ok(())
    }
}

impl<T: Render> Frames for Live<T> {
    fn frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        let viewport = size(px(width), px(height));
        if self.window.size != viewport {
            self.window.size = viewport;
            self.refresh()?;
        }
        let mut pending = input;
        loop {
            self.screen
                .frame(width, height, scale, pending, &mut |source| {
                    if self.events.borrow().is_empty() {
                        draw(source);
                    }
                })?;
            let events = std::mem::take(&mut *self.events.borrow_mut());
            if events.is_empty() {
                return Ok(());
            }
            pending = &[];
            for id in events {
                if let Some(click) = self.clicks.get(&id) {
                    let mut app = App {
                        opened: true,
                        notified: false,
                    };
                    click(&ClickEvent, &mut self.window, &mut app);
                    if app.notified {
                        self.refresh()?;
                    }
                }
            }
        }
    }
    fn needs_frame(&self) -> bool {
        self.screen.needs_frame()
    }
    fn accessibility(&self) -> &[inuit_window::Control] {
        self.screen.accessibility()
    }
    fn reader_key(&self, index: usize) -> std::borrow::Cow<'_, str> {
        self.screen.reader_key(index)
    }
    fn key_capture(&mut self) -> Option<Rc<std::cell::Cell<bool>>> {
        self.screen.key_capture()
    }
    fn pointing_hand(&self) -> bool {
        self.screen.pointing_hand()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Input::{PressDown, PressUp};

    struct Count(u32);
    impl Render for Count {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().flex().justify_center().child(
                div()
                    .id("count")
                    .w(px(60.))
                    .h(px(40.))
                    .child(self.0.to_string())
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.0 += 1;
                        cx.notify();
                    })),
            )
        }
    }

    #[test]
    fn release_updates_the_current_button_in_one_frame() {
        use inuit_window::Key;
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut window = Window {
            size: size(px(100.), px(60.)),
            rem_size: px(16.),
        };
        let view = Entity(Rc::new(RefCell::new(Count(0))));
        let scene = view.scene(&mut window).unwrap();
        let host = inuit::Host::new(font.to_vec(), 0).unwrap().with_rounded_layout();
        let mut live = Live::new(host, view, window, scene).unwrap();
        let mut frame = |width, input: &[Input], expected: &str| {
            let mut draws = 0;
            live.frame(width, 60., 1., input, &mut |_| draws += 1)
                .unwrap();
            assert_eq!(draws, 1);
            assert_eq!(live.accessibility()[0].name, expected);
        };
        frame(100., &[], "0");
        frame(100., &[PressDown(50., 20.)], "0");
        frame(100., &[PressUp(95., 20.)], "0");
        frame(100., &[PressDown(50., 20.), PressUp(50., 20.)], "1");
        frame(300., &[], "1");
        frame(300., &[PressDown(50., 20.), PressUp(50., 20.)], "1");
        frame(300., &[PressDown(150., 20.), PressUp(150., 20.)], "2");
        frame(300., &[Input::Key(Key::Tab)], "2");
        frame(300., &[Input::Key(Key::Enter)], "3");
        frame(300., &[Input::Key(Key::Enter)], "4");
        // A centered button at [20.5, 80.5) rounds to [21, 81). Check
        // both edges again after a retained update changes the label.
        frame(101., &[], "4");
        frame(101., &[PressDown(20.75, 20.), PressUp(20.75, 20.)], "4");
        frame(101., &[PressDown(80.75, 20.), PressUp(80.75, 20.)], "5");
        frame(101., &[PressDown(21., 20.), PressUp(21., 20.)], "6");
        frame(101., &[PressDown(81., 20.), PressUp(81., 20.)], "6");
        assert_eq!(live.accessibility()[0].rect, [21., 0., 60., 40.]);
    }

    #[test]
    fn notification_replaces_controls_and_ignores_removed_actions() {
        struct Panel(bool);
        impl Render for Panel {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let open = self.0;
                let row = div().size_full().flex().child(
                    div()
                        .id("toggle")
                        .w(px(70.))
                        .h(px(50.))
                        .bg(if open { green() } else { red() })
                        .child(if open { "Close" } else { "Open" })
                        .on_click(cx.listener(move |view, _, _, cx| {
                            view.0 = !open;
                            cx.notify();
                        })),
                );
                if open {
                    row.child(
                        div()
                            .id("extra")
                            .w(px(70.))
                            .h(px(50.))
                            .child("Extra")
                            .on_click(|_, _, _| panic!("removed action fired")),
                    )
                } else {
                    row
                }
            }
        }
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut window = Window {
            size: size(px(160.), px(60.)),
            rem_size: px(16.),
        };
        let view = Entity(Rc::new(RefCell::new(Panel(false))));
        let scene = view.scene(&mut window).unwrap();
        let host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let mut live = Live::new(host, view, window, scene).unwrap();
        let frame = |live: &mut Live<Panel>, input: &[Input]| {
            let mut draws = 0;
            live.frame(160., 60., 1., input, &mut |_| draws += 1)
                .unwrap();
            assert_eq!(draws, 1);
            let controls = live.accessibility();
            // The first control is the toggle. Exclude its text and other labels.
            controls
                .iter()
                .filter(|c| c.role == controls[0].role)
                .map(|c| c.name.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(frame(&mut live, &[]), ["Open"]);
        assert_eq!(
            frame(&mut live, &[Input::Tap(30., 20.)]),
            ["Close", "Extra"]
        );
        let stale = live
            .accessibility()
            .iter()
            .find(|c| c.name == "Extra" && c.role == live.accessibility()[0].role)
            .unwrap()
            .activate
            .clone();
        assert_eq!(
            frame(&mut live, &[Input::Tap(30., 20.), Input::Tap(110., 20.)]),
            ["Open"]
        );
        assert_eq!(
            frame(&mut live, &[Input::Tap(30., 20.)]),
            ["Close", "Extra"]
        );
        stale();
        assert_eq!(frame(&mut live, &[]), ["Close", "Extra"]);
    }
}
