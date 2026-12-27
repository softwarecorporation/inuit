use super::*;
use inuit_window::{Frames, Input};
use std::collections::HashMap;

#[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
mod origin;

pub(super) struct Scene {
    pub ir: Vec<u8>,
    pub data: Vec<u8>,
    pub clicks: HashMap<String, Click>,
    pub keys: Keys,
}

// Inuit reads numbers up to 2 as multiples and larger numbers as pixels.
// Only larger multiples need recomputing when a descendant changes font size.
fn resolve_lengths(
    node: &mut Value,
    data: &mut serde_json::Map<String, Value>,
    rem: Pixels,
    mut font: f32,
    mut multiple: Option<f32>,
) -> Result<(), String> {
    let resolve = |value: &mut Value| {
        if let Some(n) = value.get("rem").and_then(Value::as_f64) {
            *value = (n as f32 * rem.0).into();
        }
    };
    if let Some(spacing) = node.get_mut("spacing") {
        resolve(spacing);
    }
    if let Some(style) = node.get_mut("style").and_then(Value::as_object_mut) {
        style.values_mut().for_each(resolve);
        // A numeric zero means Auto in View IR. A bound zero is a fixed
        // length. GPUI still reserves space for padding and borders.
        for (size, binding, start, end) in [
            ("width", "widthBind", "paddingLeft", "paddingRight"),
            ("height", "heightBind", "paddingTop", "paddingBottom"),
        ] {
            if style.get(size).and_then(Value::as_f64) != Some(0.) {
                continue;
            }
            let px = |key: &str| style.get(key).and_then(Value::as_f64).unwrap_or(0.);
            let edges = px(start) + px(end) + 2. * px("borderWidth");
            if edges > 0. {
                style.insert(size.into(), edges.into());
            } else {
                style.remove(size);
                style.insert(binding.into(), "zero".into());
                data.entry("zero").or_insert(0.into());
            }
        }
        let size = style.get("fontSize").and_then(Value::as_f64);
        if let Some(n) = size {
            font = n as f32;
        }
        let height = if let Some(value) = style.get_mut("lineHeight") {
            multiple = None;
            if let Some(n) = value.get("fraction").and_then(Value::as_f64) {
                let n = n as f32;
                if n <= 2. {
                    *value = n.into();
                    None
                } else {
                    multiple = Some(n);
                    Some(font * n)
                }
            } else {
                Some(value.as_f64().ok_or("invalid line height")? as f32)
            }
        } else {
            size.and(multiple).map(|n| font * n)
        };
        if let Some(px) = height {
            if !px.is_finite() || px < 0. {
                return Err("invalid line height".into());
            }
            if px <= 2. {
                style.remove("lineHeight");
                let classes = style.entry("classes").or_insert_with(|| json!([]));
                classes
                    .as_array_mut()
                    .unwrap()
                    .push(format!("leading-[{px}px]").into());
            } else {
                style.insert("lineHeight".into(), px.into());
            }
        }
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        for child in children {
            resolve_lengths(child, data, rem, font, multiple)?;
        }
    }
    Ok(())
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
            stopped: false,
        };
        let AnyElement(root, handlers, keys) =
            self.0.borrow_mut().render(window, &mut cx).into_element();
        let mut root =
            root.unwrap_or_else(|| json!({"kind":"stack","axis":"column","children":[]}));
        window.update_tabs(&keys);
        let style = &mut root["style"];
        if style.get("fontSize").is_none() {
            style["fontSize"] = window.rem_size().0.into();
        }
        // GPUI 0.2.2 TextStyle defaults to phi(), relative to each leaf's font.
        if style.get("lineHeight").is_none() {
            style["lineHeight"] = json!({"fraction": PHI});
        }
        let mut clicks = HashMap::new();
        for (id, handler) in handlers {
            if id.is_empty() || clicks.insert(id, handler).is_some() {
                return Err("each clickable div needs a unique nonempty id".into());
            }
        }
        let mut data = serde_json::Map::new();
        if !clicks.is_empty() || !keys.is_empty() {
            bind_text(&mut root, &mut data);
        }
        // Number text bindings before adding any shared size binding.
        let rem = window.rem_size();
        resolve_lengths(&mut root, &mut data, rem, rem.0, None)?;
        Ok(Scene {
            ir: serde_json::to_vec(&json!({"version":7,"root":[root]}))
                .map_err(|e| e.to_string())?,
            data: serde_json::to_vec(&data).map_err(|e| e.to_string())?,
            clicks,
            keys,
        })
    }
}

pub(super) struct Live<T> {
    view: Entity<T>,
    window: Window,
    screen: inuit::ScreenFrames,
    ir: Vec<u8>,
    clicks: HashMap<String, Click>,
    keys: Keys,
    shift: bool,
    wayland: bool,
    #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
    origin: origin::Keyboard,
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
            keys: scene.keys,
            shift: false,
            wayland: false,
            #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
            origin: origin::Keyboard::default(),
            events,
        })
    }

    fn refresh(&mut self) -> Result<bool, String> {
        let scene = self.view.scene(&mut self.window)?;
        let replaced = scene.ir != self.ir;
        if replaced {
            self.screen.replace_ir(scene.ir.clone(), &scene.data)?;
            self.ir = scene.ir;
        } else {
            self.screen.handle().set_data(&scene.data)?;
        }
        self.clicks = scene.clicks;
        self.keys = scene.keys;
        Ok(replaced)
    }

    fn dispatch_key(&mut self, event: &KeyDownEvent) -> Result<bool, String> {
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let routed = self.keys.dispatch(event, &mut self.window, &mut app);
        if app.notified {
            self.refresh()?;
        }
        Ok(routed)
    }

    fn dispatch_clicks(&mut self) -> Result<(), String> {
        let events = std::mem::take(&mut *self.events.borrow_mut());
        for id in events {
            if let Some(click) = self.clicks.get(&id) {
                let mut app = App {
                    opened: true,
                    notified: false,
                    stopped: false,
                };
                click(&ClickEvent, &mut self.window, &mut app);
                if app.notified {
                    self.refresh()?;
                }
            }
        }
        Ok(())
    }

    fn screen_frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        let mut pending = input;
        loop {
            self.screen
                .frame(width, height, scale, pending, &mut |source| {
                    if self.events.borrow().is_empty() {
                        draw(source);
                    }
                })?;
            if self.events.borrow().is_empty() {
                return Ok(());
            }
            self.dispatch_clicks()?;
            pending = &[];
        }
    }
}

#[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
impl<T: Render> inuit_window::LinuxFrames for Live<T> {
    fn linux_press(
        &mut self,
        index: usize,
        evdev: u32,
        keysym: u32,
        shift: bool,
        pending: bool,
        prefix: bool,
    ) {
        self.origin
            .press(index, evdev, keysym, shift, pending, prefix);
    }
}

impl<T: Render> Frames for Live<T> {
    #[cfg(target_os = "linux")]
    fn wayland_keyboard(&mut self) {
        self.wayland = true;
    }

    #[cfg(target_os = "macos")]
    fn handles_escape(&self) -> bool {
        self.keys.has_listeners()
    }

    fn frame(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        self.frame_with_repeats(width, height, scale, input, &[], draw)
    }

    fn frame_with_repeats(
        &mut self,
        width: f32,
        height: f32,
        scale: f32,
        input: &[Input],
        repeats: &[usize],
        draw: &mut dyn FnMut(inuit_gpu::Source<'_>),
    ) -> Result<(), String> {
        let viewport = size(px(width), px(height));
        if self.window.size != viewport {
            self.window.size = viewport;
            self.refresh()?;
        }
        if self.keys.is_empty() {
            #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
            {
                // A resize can restore listeners mid-repeat. Remember which
                // physical key started it even when nobody handles this frame.
                for (i, item) in input.iter().enumerate() {
                    while self.origin.take_prefix(i).is_some() {}
                    if let Input::Text(_) = item {
                        self.origin
                            .take(i, self.wayland, repeats.binary_search(&i).is_ok());
                    }
                }
                self.origin.queued.clear();
            }
            return self.screen_frame(width, height, scale, input, draw);
        }
        // A trailing compose prefix still needs dispatch after the last pointer event.
        let last_input = input.len();
        #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
        let last_input = last_input
            + usize::from(
                self.origin
                    .queued
                    .back()
                    .is_some_and(|(i, _)| *i == input.len()),
            );
        let mut start = 0;
        for i in 0..=input.len() {
            #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
            while let Some(prefix) = self.origin.take_prefix(i) {
                if start < i {
                    self.screen_frame(width, height, scale, &input[start..i], &mut |_| {})?;
                    start = i;
                }
                self.dispatch_key(&prefix)?;
            }
            let Some(item) = input.get(i) else { break };
            let held = self.wayland && repeats.binary_search(&i).is_ok();
            #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
            let event = if let Input::Text(_) = item {
                self.origin.take(i, self.wayland, held)
            } else {
                None
            };
            #[cfg(not(all(target_os = "linux", feature = "linux-key-origin")))]
            let event: Option<KeyDownEvent> = None;
            let mut event = event.or_else(|| KeyDownEvent::from_input(item, &mut self.shift));
            if let Some(key) = &mut event {
                key.is_held = held;
            }
            if event.is_none() && !matches!(item, Input::PressDown(..) | Input::Tap(..)) {
                continue;
            }
            // Earlier clicks can move focus or replace the listeners. Present only
            // the final frame, and never activate an Inuit button with a routed key.
            if start < i {
                self.screen_frame(width, height, scale, &input[start..i], &mut |_| {})?;
                start = i;
            }
            if let Input::PressDown(x, y) | Input::Tap(x, y) = item {
                let tap = matches!(item, Input::Tap(..));
                let mut target = None;
                let mut held = None;
                let mut presented = false;
                start = i + 1;
                self.screen
                    .show(&input[i..start], width, height, scale, &mut |frame| {
                        if let Some(index) = frame.hit(*x, *y) {
                            target = self
                                .keys
                                .hit(frame, index)
                                .1
                                .filter(|h| !h.is_focused(&self.window));
                            if target.is_some() {
                                held = frame
                                    .screen
                                    .pressable(index)
                                    .map(|id| frame.screen.nodes[id as usize].key.to_owned());
                            }
                        }
                        if target.is_none()
                            && start == last_input
                            && self.events.borrow().is_empty()
                        {
                            presented = true;
                            draw(inuit_gpu::Source {
                                records: frame.records,
                                masks: &frame.pages,
                                pictures: &frame.images,
                                marks: &frame.marks,
                            });
                        }
                    })?;
                if presented {
                    return Ok(());
                }
                if let Some(handle) = target {
                    self.window.focus(handle);
                    let replaced = self.refresh()?;
                    if (replaced || tap)
                        && let Some(held) = held
                    {
                        // Even a text-only refresh can move a button before release.
                        let mut same = false;
                        self.screen.show(&[], width, height, scale, &mut |frame| {
                            same = frame
                                .hit(*x, *y)
                                .and_then(|n| frame.screen.pressable(n))
                                .is_some_and(|id| frame.screen.nodes[id as usize].key == held);
                        })?;
                        if tap && !same {
                            // show processes queued activations before our single tap.
                            // Cancel only its trailing click, even if IDs repeat.
                            self.events.borrow_mut().pop_if(|id| *id == held);
                        } else if !tap && same {
                            // Replacing the document cleared the original press.
                            start = i;
                        }
                    }
                }
                if tap {
                    self.dispatch_clicks()?;
                }
                continue;
            }
            // An unfocused Tab must not give an Inuit button a separate focus
            // that Enter or Space can activate behind the view's back.
            if let Some(event) = event
                && (self.dispatch_key(&event)? || event.keystroke.key == "tab")
            {
                start = i + 1;
            }
        }
        self.screen_frame(width, height, scale, &input[start..], draw)
    }

    fn needs_frame(&self) -> bool {
        #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
        if !self.origin.queued.is_empty() {
            return true;
        }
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

    #[test]
    fn invisible_text_keeps_its_width_but_leaves_the_readout() {
        struct Panel {
            mode: usize,
            clicks: String,
        }
        impl Render for Panel {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let button = |id: &'static str| {
                    div()
                        .id(id)
                        .flex()
                        .on_click(cx.listener(move |v, _, _, _| v.clicks.push_str(id)))
                };
                let child = button("c")
                    .child("Child")
                    .child(div().visible().child("Leaf"));
                let child = match self.mode {
                    1 => child.invisible(),
                    2 => child.hidden(),
                    _ => child,
                };
                let root = div()
                    .size_full()
                    .flex()
                    .child(button("p").child("Parent").child(child))
                    .child(button("s").child("Sibling"))
                    .child(div().invisible().child("Passive"));
                if self.mode == 3 {
                    root.invisible()
                } else {
                    root
                }
            }
        }
        let view = Entity(Rc::new(RefCell::new(Panel {
            mode: 0,
            clicks: String::new(),
        })));
        let mut window = Window::new(size(px(320.), px(60.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let mut live = Live::new(host, view, window, scene).unwrap();
        let frame = |live: &mut Live<Panel>| live.frame(320., 60., 1., &[], &mut |_| {}).unwrap();
        frame(&mut live);
        let sibling = &live.accessibility()[5];
        let (path, x) = (sibling.path.clone(), sibling.rect[0]);
        let stale = live.accessibility()[2].activate.clone();
        for mode in [1, 2, 3, 0] {
            live.view.0.borrow_mut().mode = mode;
            live.refresh().unwrap();
            stale();
            frame(&mut live);
            assert!(live.view.0.borrow().clicks.is_empty());
            let controls = live.accessibility();
            if mode == 3 {
                assert!(controls.is_empty());
                continue;
            }
            let names: Vec<_> = controls.iter().map(|c| c.name.as_str()).collect();
            if mode == 0 {
                assert_eq!(
                    names,
                    [
                        "Parent Child Leaf",
                        "Parent",
                        "Child Leaf",
                        "Child",
                        "Leaf",
                        "Sibling",
                        "Sibling"
                    ]
                );
                (controls[2].activate)();
            } else {
                assert_eq!(names, ["Parent", "Parent", "Sibling", "Sibling"]);
            }
            let sibling = &controls[controls.len() - 2];
            assert_eq!(sibling.path, path);
            if mode == 2 {
                assert!(sibling.rect[0] < x);
            } else {
                assert_eq!(sibling.rect[0], x);
            }
            (controls[0].activate)();
            (sibling.activate)();
            frame(&mut live);
            assert_eq!(
                std::mem::take(&mut live.view.0.borrow_mut().clicks),
                if mode == 0 { "cps" } else { "ps" }
            );
        }
    }

    #[test]
    fn zero_width_preserves_label_ink_without_expanding_the_hit_box() {
        struct Label(f32, bool);
        impl Render for Label {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let label = div()
                    .id("label")
                    .w(px(self.0))
                    .h(px(6.))
                    .flex_none()
                    .text_size(px(24.))
                    .line_height(px(0.25))
                    .text_color(rgb(0xffffff))
                    .on_click(|_, _, _| {})
                    .child("g");
                div()
                    .pl(px(7.))
                    .pt(px(19.))
                    .bg(rgb(0x19283a))
                    .child(if self.1 { label.invisible() } else { label })
            }
        }
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut host = inuit::Host::new(font.to_vec(), 0)
            .unwrap()
            .with_device_layout()
            .with_aligned_baselines();
        for scale in [1., 2.] {
            let mut paint = |width, invisible| {
                let view = Entity(Rc::new(RefCell::new(Label(width, invisible))));
                let scene = view
                    .scene(&mut Window::new(size(px(64.), px(48.))))
                    .unwrap();
                let frame = host.frame(&scene.ir, &scene.data, 64., 48., scale).unwrap();
                let label = frame.screen.find("label").unwrap();
                let rect = frame.layout.nodes[label as usize].rect;
                assert_eq!((rect.w, rect.h), (width * scale, 6. * scale));
                let hit = frame
                    .hit(12. * scale, 21. * scale)
                    .and_then(|n| frame.screen.pressable(n));
                assert_eq!(hit, (width > 0. && !invisible).then_some(label));
                let pixels = inuit::software(&frame);
                if invisible {
                    assert!(pixels.as_chunks::<4>().0.iter().all(|p| p[..3] == [0x3a, 0x28, 0x19]));
                    return pixels;
                }
                // The descender extends below the box, and the top of the
                // glyph is above it. A filled or clipped box cannot pass.
                let stride = 64 * scale as usize * 4;
                let has_ink = |rows: &[u8]| rows.as_chunks::<4>().0.iter().any(|p| p[0] > 80);
                assert!(has_ink(&pixels[..19 * scale as usize * stride]));
                assert!(has_ink(&pixels[25 * scale as usize * stride..]));
                pixels
            };
            let ink = paint(0., false);
            paint(0., true);
            paint(32., true);
            if scale == 2. {
                assert!(ink == paint(32., false));
            }
        }
    }

    #[test]
    fn zero_dimensions_do_not_fit_the_child() {
        struct Boxes;
        impl Render for Boxes {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let item = || div().flex_none().child(div().size(px(12.)).flex_none());
                let boxes = div()
                    .flex_col()
                    .items_start()
                    .child(item().id("zero").w(px(0.)).h(rems(0.)))
                    .child(item().id("padded").size(px(0.)).pl(rems(0.5)).py(px(2.)))
                    .child(item().id("auto").min_w(px(0.)));
                window.set_rem_size(px(20.));
                boxes
            }
        }
        let view = Entity(Rc::new(RefCell::new(Boxes)));
        let scene = view
            .scene(&mut Window::new(size(px(80.), px(60.))))
            .unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let frame = host.frame(&scene.ir, &scene.data, 80., 60., 1.).unwrap();
        let dimensions = |id| {
            let rect = frame.layout.nodes[frame.screen.find(id).unwrap() as usize].rect;
            (rect.w, rect.h)
        };
        assert_eq!(dimensions("zero"), (0., 0.));
        assert_eq!(dimensions("padded"), (10., 4.));
        assert_eq!(dimensions("auto"), (12., 12.));
    }

    #[test]
    fn display_and_visibility_keep_distinct_focus_routes_and_gaps() {
        struct Strip {
            mode: usize,
            handles: [FocusHandle; 3],
            log: String,
        }
        impl Render for Strip {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let tile = |i: usize, id: &'static str| {
                    div()
                        .id(id)
                        .size(px(16.))
                        .track_focus(&self.handles[i])
                        .on_key_down(cx.listener(move |s, _, _, _| s.log.push_str(id)))
                };
                let child = tile(1, "c")
                    .visible()
                    .bg(red())
                    .on_click(cx.listener(|s, _, _, _| s.log.push('c')));
                let middle = tile(0, "p").child(child);
                let middle = match self.mode {
                    0 => middle.visible().invisible(),
                    1 => middle.hidden().visible(),
                    _ => middle.hidden().flex().invisible().visible(),
                };
                let root = div()
                    .size_full()
                    .flex()
                    .gap(px(3.))
                    .bg(black())
                    .child(div().size(px(8.)))
                    .child(middle)
                    .child(div().w(px(0.)).h(px(16.)).bg(red()))
                    .child(
                        tile(2, "s")
                            .bg(blue())
                            .on_click(cx.listener(|s, _, _, _| s.log.push('s'))),
                    )
                    .capture_key_down(cx.listener(|s, _, _, _| s.log.push('a')))
                    .on_key_down(cx.listener(|s, _, _, _| s.log.push('b')));
                if self.mode == 3 { root.hidden() } else { root }
            }
        }
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Strip {
            mode: 0,
            handles: std::array::from_fn(|_| cx.focus_handle().tab_stop(true)),
            log: String::new(),
        });
        let mut window = Window::new(size(px(64.), px(20.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let host = || {
            inuit::Host::new(font.to_vec(), 0)
                .unwrap()
                .with_device_layout()
        };
        let mut live = Live::new(host(), view, window, scene).unwrap();
        let handles = live.view.0.borrow().handles.clone();
        live.view.0.borrow_mut().mode = 3;
        live.refresh().unwrap();
        live.frame(64., 20., 1., &[Input::Tap(15., 4.)], &mut |_| {})
            .unwrap();
        assert!(live.view.0.borrow().log.is_empty());
        assert!(live.accessibility().is_empty());
        for (mode, left, route, tap, next) in [
            (0, 33, "ab", "", 2),
            (1, 14, "", "s", 0),
            (2, 33, "acpb", "c", 0),
            (0, 33, "ab", "", 2),
        ] {
            live.view.0.borrow_mut().mode = mode;
            live.refresh().unwrap();
            handles[1].focus(&mut live.window);
            live.frame(64., 20., 1., &[Input::Text("x".into())], &mut |_| {})
                .unwrap();
            assert_eq!(std::mem::take(&mut live.view.0.borrow_mut().log), route);
            handles[2].focus(&mut live.window);
            live.window.focus_next();
            assert!(handles[next].is_focused(&live.window));
            if mode == 1 {
                live.frame(64., 20., 1., &[Input::Text("x".into())], &mut |_| {})
                    .unwrap();
                assert_eq!(std::mem::take(&mut live.view.0.borrow_mut().log), "apb");
            }
            live.frame(64., 20., 1., &[Input::Tap(15., 4.)], &mut |_| {})
                .unwrap();
            assert_eq!(std::mem::take(&mut live.view.0.borrow_mut().log), tap);
            assert!(handles[if mode == 2 { 1 } else { 2 }].is_focused(&live.window));

            let scene = live.view.scene(&mut live.window).unwrap();
            let mut fresh = host();
            let pixels =
                inuit::software(&fresh.frame(&scene.ir, &scene.data, 64., 20., 1.).unwrap());
            let mut retained = vec![];
            live.screen
                .show(&[], 64., 20., 1., &mut |frame| {
                    retained = inuit::software(frame)
                })
                .unwrap();
            assert!(pixels == retained, "stale pixels in mode {mode}");
            for x in 0..64 {
                let expected = if (left..left + 16).contains(&x) {
                    [255, 0, 0] // BGRA
                } else if mode == 2 && (11..27).contains(&x) {
                    [0, 0, 255]
                } else {
                    [0; 3]
                };
                let at = (64 * 4 + x) * 4;
                assert_eq!(pixels[at..at + 3], expected, "mode {mode}, x={x}");
            }
        }
    }

    #[test]
    fn labels_inherit_weight_and_line_units_after_render() {
        struct Labels;
        impl Render for Labels {
            fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let labels = div()
                    .flex()
                    .flex_col()
                    .font_weight(FontWeight::SEMIBOLD)
                    .line_height(px(21.5))
                    .child("A\nB")
                    .child(
                        div()
                            .font_weight(FontWeight::NORMAL)
                            .line_height(rems(1.5))
                            .child("C"),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .line_height(relative(2.5))
                            .child("D")
                            .child(div().text_size(rems(0.5)).child("E"))
                            .child(div().line_height(relative(2.)).child("F")),
                    )
                    .child(div().border_dashed().line_height(px(2.)).child("G\nH"))
                    .child(div().line_height(rems(0.125)).child("I"))
                    .child("J");
                window.set_rem_size(px(12.));
                labels
            }
        }
        let view = Entity(Rc::new(RefCell::new(Labels)));
        let scene = view
            .scene(&mut Window::new(size(px(160.), px(240.))))
            .unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist[wght].ttf");
        let mut host = inuit::Host::new(font.to_vec(), 0).unwrap();
        for scale in [1., 2.] {
            let frame = host
                .frame(&scene.ir, &scene.data, 160., 240., scale)
                .unwrap();
            let mut rows: Vec<_> = frame
                .screen
                .nodes
                .iter()
                .zip(frame.layout.nodes.iter())
                .filter_map(|(node, layout)| {
                    let text = layout.text?;
                    Some((
                        node.text,
                        node.style.font_weight,
                        text.lines,
                        text.height / scale,
                    ))
                })
                .collect();
            rows.sort_by_key(|row| row.0);
            assert_eq!(
                rows,
                [
                    ("A\nB", 600, 2, 43.),
                    ("C", 400, 1, 18.),
                    ("D", 600, 1, 25.),
                    ("E", 600, 1, 15.),
                    ("F", 600, 1, 20.),
                    ("G\nH", 600, 2, 4.),
                    ("I", 600, 1, 1.5),
                    ("J", 600, 1, 21.5),
                ]
            );
        }
    }

    #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
    #[test]
    fn resizing_listeners_preserves_the_current_physical_key() {
        use inuit_window::LinuxFrames;
        struct Probe(FocusHandle, Vec<(String, bool)>);
        impl Render for Probe {
            fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let root = div().id("click").size_full().on_click(|_, _, _| {});
                if w.viewport_size().width.0 < 100. {
                    return root;
                }
                self.0.focus(w);
                root.track_focus(&self.0).on_key_down(cx.listener(
                    |probe, event: &KeyDownEvent, _, _| {
                        probe.1.push((event.keystroke.key.clone(), event.is_held));
                    },
                ))
            }
        }
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Probe(cx.focus_handle(), vec![]));
        let mut window = Window::new(size(px(80.), px(60.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let mut live = Live::new(host, view, window, scene).unwrap();
        live.wayland_keyboard();
        live.linux_press(0, 39, 0xf6, false, false, false);
        live.frame(120., 60., 1., &[Input::Text("ö".into())], &mut |_| {})
            .unwrap();
        let w = [Input::Text("w".into())];
        live.frame(80., 60., 1., &w, &mut |_| {}).unwrap();
        live.frame_with_repeats(120., 60., 1., &w, &[0], &mut |_| {})
            .unwrap();
        assert_eq!(
            live.view.0.borrow().1,
            [(";".into(), false), ("w".into(), true)]
        );
    }

    #[test]
    fn explicit_tab_order_matches_gpui_x11() {
        use inuit_window::Key::{BackTab, Tab, Up};
        struct Row {
            a: FocusHandle,
            skipped: FocusHandle,
            log: String,
        }
        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let item = |id: &'static str| {
                    div()
                        .size(px(20.))
                        .id(id)
                        .on_key_down(cx.listener(move |row, _, _, _| {
                            row.log.push_str(id);
                        }))
                };
                div()
                    .flex()
                    .size_full()
                    .child(item("A").track_focus(&self.a))
                    .child(item("B").tab_index(-1))
                    .child(item("C").tab_index(2))
                    .child(item("D").track_focus(&self.skipped).tab_index(1))
                    .child(item("E").tab_index(0))
                    .child(item("F").tab_index(1).tab_stop(false))
                    .child(div().tab_index(-2).on_key_down(|_, _, _| panic!()))
                    .on_key_down(cx.listener(|_, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "tab" {
                            if event.keystroke.modifiers.shift {
                                window.focus_prev();
                            } else {
                                window.focus_next();
                            }
                            cx.notify();
                        }
                    }))
            }
        }
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Row {
            a: cx.focus_handle().tab_index(2).tab_stop(true),
            skipped: cx.focus_handle().tab_index(1),
            log: String::new(),
        });
        let mut window = Window::new(size(px(140.), px(20.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut live = Live::new(
            inuit::Host::new(font.to_vec(), 0).unwrap(),
            view,
            window,
            scene,
        )
        .unwrap();
        let mut send = |inputs: &[Input]| {
            live.frame(140., 20., 1., inputs, &mut |_| {}).unwrap();
            std::mem::take(&mut live.view.0.borrow_mut().log)
        };
        assert_eq!(send(&[Input::Key(Tab), Input::Key(BackTab)]), "");
        // A and C tie. Re-render after each step, wrapping in both directions.
        assert_eq!(send(&[Input::Tap(10., 10.)]), "");
        assert_eq!(
            send(&[Tab, Tab, Tab, Tab, BackTab, BackTab, BackTab, BackTab, Up].map(Input::Key)),
            "ACBEAEBCA"
        );
        // D is pointer-focusable but its handle overrides the div's tab stop.
        assert_eq!(
            send(&[
                Input::Tap(70., 10.),
                Input::Key(Tab),
                Input::Key(Up),
                Input::Tap(70., 10.),
                Input::Key(BackTab),
                Input::Key(Up)
            ]),
            "DADE"
        );
    }

    #[test]
    fn tab_groups_order_descendants_by_path_and_keep_pointer_focus() {
        use inuit_window::Key::{BackTab, Tab};
        struct Groups(Vec<FocusHandle>);
        impl Render for Groups {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                let item = |i: usize| div().size(px(20.)).track_focus(&self.0[i]);
                div()
                    .flex()
                    .size_full()
                    .child(
                        div()
                            .flex()
                            .tab_group()
                            .tab_index(2)
                            .track_focus(&self.0[7])
                            .child(item(0))
                            .child(item(1))
                            .child(item(2)),
                    )
                    .child(
                        div()
                            .flex()
                            .tab_index(2)
                            .tab_group()
                            .child(item(3))
                            .child(item(4))
                            .child(div().tab_group().tab_index(3).child(item(5))),
                    )
                    .child(item(6))
                    .on_key_down(|event, window, _| {
                        if event.keystroke.modifiers.shift {
                            window.focus_prev();
                        } else {
                            window.focus_next();
                        }
                    })
            }
        }
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| {
            Groups(
                [3, -2, 1, 3, -4, -5, 2, -5]
                    .into_iter()
                    .enumerate()
                    .map(|(i, index)| cx.focus_handle().tab_index(index).tab_stop(i != 2))
                    .collect(),
            )
        });
        let mut window = Window::new(size(px(140.), px(20.)));
        // The group's own handle is at [-5], not at the group's prefix [2].
        window.focus(&view.0.borrow().0[7]);
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut live = Live::new(
            inuit::Host::new(font.to_vec(), 0).unwrap(),
            view,
            window,
            scene,
        )
        .unwrap();
        let mut send = |input| {
            live.frame(140., 20., 1., &[input], &mut |_| {}).unwrap();
            live.view
                .0
                .borrow()
                .0
                .iter()
                .position(|h| h.is_focused(&live.window))
                .unwrap()
        };
        // [2] precedes [2,-4]. Both [2,3] stops precede [2,3,-5].
        for expected in [6, 4, 1, 0, 3, 5, 7] {
            assert_eq!(send(Input::Key(Tab)), expected);
        }
        assert_eq!(send(Input::Tap(50., 10.)), 2);
        assert_eq!(send(Input::Key(BackTab)), 1);
        assert_eq!(send(Input::Tap(50., 10.)), 2);
        assert_eq!(send(Input::Key(Tab)), 0);
    }

    #[test]
    fn keys_follow_focus_and_refresh_listeners_in_input_order() {
        use inuit_window::Key;
        struct Board {
            first: FocusHandle,
            second: FocusHandle,
            log: String,
        }
        impl Render for Board {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let initial = self.log.is_empty();
                div()
                    .size_full()
                    .capture_key_down(cx.listener(|board, event: &KeyDownEvent, window, cx| {
                        match event.keystroke.key.as_str() {
                            "escape" => {
                                board.log.push('!');
                                cx.stop_propagation();
                            }
                            "tab" => {
                                board.log.push('r');
                                board.second.focus(window);
                            }
                            _ => {}
                        }
                    }))
                    .on_key_down(cx.listener(|board, _, _, _| board.log.push('R')))
                    .child(div().size(px(0.)))
                    .child(
                        div()
                            .track_focus(&self.first)
                            .id("start")
                            .size(px(40.))
                            .bg(if self.first.is_focused(window) {
                                white()
                            } else {
                                black()
                            })
                            .on_click(cx.listener(|board, _, window, _| {
                                assert!(board.first.is_focused(window));
                                board.log.push('C');
                            }))
                            .capture_key_down(cx.listener(|board, _, _, _| board.log.push('a')))
                            .on_key_down(cx.listener(|board, _, _, cx| {
                                board.log.push('A');
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .size(px(40.))
                            .track_focus(&self.second)
                            .on_key_down(cx.listener(move |board, event: &KeyDownEvent, _, cx| {
                                assert!(!initial);
                                assert!(event.keystroke.modifiers.shift);
                                if event.is_held {
                                    board.log.push('*');
                                }
                                board.log.push_str(&event.keystroke.key);
                                cx.stop_propagation();
                            })),
                    )
            }
        }
        let mut window = Window::new(size(px(100.), px(100.)));
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Board {
            first: cx.focus_handle(),
            second: cx.focus_handle(),
            log: String::new(),
        });
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut live = Live::new(
            inuit::Host::new(font.to_vec(), 0).unwrap(),
            view,
            window,
            scene,
        )
        .unwrap();
        let mut frame = |input: &[Input]| {
            let mut draws = 0;
            live.frame(100., 100., 1., input, &mut |_| draws += 1)
                .unwrap();
            assert_eq!(draws, 1);
            live.view.0.borrow().log.clone()
        };
        assert_eq!(frame(&[Input::Key(Key::Tab), Input::Key(Key::Enter)]), "");
        assert_eq!(
            frame(&[Input::Key(Key::BackTab), Input::Text(" ".into())]),
            ""
        );
        assert_eq!(frame(&[PressDown(10., 10.)]), "");
        assert_eq!(frame(&[PressUp(10., 10.)]), "C");
        // Escape stops at the root. Tab moves focus during capture, but both
        // phases still visit the first div. Only X goes to the second div.
        assert_eq!(
            frame(&[
                Input::Key(Key::Escape),
                Input::Key(Key::Tab),
                Input::Text("X".into())
            ]),
            "C!raARx"
        );
        frame(&[Input::Key(Key::Modifier {
            modifier: "shift",
            pressed: true,
        })]);
        assert_eq!(frame(&[Input::Key(Key::Up)]), "C!raARxup");
        live.view.0.borrow_mut().log.clear();
        let mixed = [
            Input::Key(Key::Down),
            Input::Hover(None),
            Input::Key(Key::Down),
            Input::Key(Key::SelectAll),
            Input::Text("X".into()),
            Input::Text("X".into()),
        ];
        // GPUI 0.2.2 on X11 delivers repeats as ordinary key-downs.
        live.frame_with_repeats(100., 100., 1., &mixed, &[2, 4], &mut |_| {})
            .unwrap();
        assert_eq!(live.view.0.borrow().log, "downdownxx");
        #[cfg(target_os = "linux")]
        {
            live.wayland_keyboard();
            live.view.0.borrow_mut().log.clear();
            live.frame_with_repeats(100., 100., 1., &mixed, &[2, 4], &mut |_| {})
                .unwrap();
            assert_eq!(live.view.0.borrow().log, "down*down*xx");
        }

        #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
        {
            // Only the middle Ö comes from a keyboard. Adjacent commits
            // must neither claim its origin nor inherit its repeat flag.
            live.view.0.borrow_mut().log.clear();
            inuit_window::LinuxFrames::linux_press(&mut live, 1, 18, 0xd6, true, false, false);
            let input = ["Ö", "Ö", "Ö", "日本", "e\u{301}", "ö"].map(|s| Input::Text(s.into()));
            live.frame_with_repeats(100., 100., 1., &input, &[1], &mut |_| {})
                .unwrap();
            live.frame(100., 100., 1., &input, &mut |_| {}).unwrap();
            assert_eq!(live.view.0.borrow().log, "*e");
        }

        // A press focuses before release. Releasing elsewhere cancels only
        // the click. The second div has neither an id nor a click handler.
        live.view.0.borrow_mut().log.clear();
        live.frame(
            100.,
            100.,
            2.,
            &[
                PressDown(20., 60.),
                Input::Key(Key::Up),
                PressUp(20., 120.),
                Input::Tap(20., 120.),
                Input::Key(Key::Down),
                Input::Tap(180., 180.),
                Input::Key(Key::Up),
            ],
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(live.view.0.borrow().log, "aARdownup");
        // A focus style change replaces the document but leaves the button in place.
        live.frame(100., 100., 1., &[Input::Tap(10., 10.)], &mut |_| {})
            .unwrap();
        assert_eq!(live.view.0.borrow().log, "aARdownupC");
    }

    #[test]
    fn focus_relayout_does_not_transfer_a_press() {
        struct Swap(FocusHandle, String);
        impl Render for Swap {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let button = |id: &'static str| {
                    div()
                        .size(px(40.))
                        .id(id)
                        .on_click(cx.listener(move |view, _, _, _| {
                            view.1.push_str(id);
                        }))
                };
                let a = button("a").track_focus(&self.0);
                let b = button("b");
                let row = div().size_full().flex();
                if self.0.is_focused(window) {
                    row.child(b).child(a)
                } else {
                    row.child(a).child(b)
                }
            }
        }
        let mut window = Window::new(size(px(80.), px(40.)));
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Swap(cx.focus_handle(), String::new()));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut live = Live::new(
            inuit::Host::new(font.to_vec(), 0).unwrap(),
            view,
            window,
            scene,
        )
        .unwrap();
        let mut frame = |input: &[Input], expected: &str| {
            let mut draws = 0;
            live.frame(80., 40., 1., input, &mut |_| draws += 1)
                .unwrap();
            assert_eq!(draws, 1);
            assert_eq!(live.view.0.borrow().1, expected);
        };
        frame(&[PressDown(10., 10.)], "");
        frame(&[PressUp(10., 10.)], "");
        frame(&[Input::Tap(10., 10.), Input::Tap(60., 10.)], "ba");
        frame(&[PressDown(60., 10.), PressUp(60., 10.)], "baa");
        let pair = [PressDown(10., 10.), PressUp(10., 10.)];
        let tap = [Input::Tap(10., 10.)];
        for input in [&pair[..], &tap[..]] {
            live.window.focus = None;
            live.refresh().unwrap();
            live.view.0.borrow_mut().1.clear();
            let mut draws = 0;
            live.frame(80., 40., 1., input, &mut |_| draws += 1)
                .unwrap();
            assert_eq!(draws, 1);
            assert!(live.view.0.borrow().0.is_focused(&live.window));
            assert_eq!(live.view.0.borrow().1, "", "{input:?}");
        }
        live.window.focus = None;
        live.refresh().unwrap();
        live.frame(80., 40., 1., &[], &mut |_| {}).unwrap();
        // Both queued activations must survive cancellation, including A itself.
        (live.accessibility()[1].activate)();
        (live.accessibility()[0].activate)();
        live.frame(80., 40., 1., &tap, &mut |_| {}).unwrap();
        assert_eq!(live.view.0.borrow().1, "ba");
    }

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
        let mut window = Window::new(size(px(100.), px(60.)));
        let view = Entity(Rc::new(RefCell::new(Count(0))));
        let scene = view.scene(&mut window).unwrap();
        let host = inuit::Host::new(font.to_vec(), 0)
            .unwrap()
            .with_rounded_layout();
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
        let mut window = Window::new(size(px(160.), px(60.)));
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
