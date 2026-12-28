use super::keys::NamedPath;
use super::*;
use inuit_window::{Frames, Input};
use std::collections::HashMap;

#[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
mod origin;

pub(super) struct ClickRoute {
    listeners: Vec<Click>,
    ancestors: Option<Rc<NamedPath>>,
}

pub(super) struct Scene {
    pub ir: Vec<u8>,
    pub data: Vec<u8>,
    pub clicks: HashMap<String, ClickRoute>,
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
        let mut scene = self.render_scene(window)?;
        scene.install_routes(window, None);
        Ok(scene)
    }

    fn render_scene(&self, window: &mut Window) -> Result<Scene, String> {
        let mut cx = Context {
            view: Rc::downgrade(&self.0),
            notified: false,
            stopped: false,
        };
        let AnyElement(root, handlers, keys) =
            self.0.borrow_mut().render(window, &mut cx).into_element();
        let mut root =
            root.unwrap_or_else(|| json!({"kind":"stack","axis":"column","children":[]}));
        let style = &mut root["style"];
        if style.get("fontSize").is_none() {
            style["fontSize"] = window.rem_size().0.into();
        }
        // GPUI 0.2.2 TextStyle defaults to phi(), relative to each leaf's font.
        if style.get("lineHeight").is_none() {
            style["lineHeight"] = json!({"fraction": PHI});
        }
        let mut clicks = HashMap::with_capacity(handlers.len());
        for (id, listeners) in handlers {
            let route = ClickRoute {
                listeners,
                ancestors: None,
            };
            if id.is_empty() || clicks.insert(id, route).is_some() {
                return Err("each clickable div needs a unique nonempty id".into());
            }
        }
        let mut data = serde_json::Map::new();
        if !clicks.is_empty() || keys.will_route() {
            bind_text(&mut root, &mut data);
        }
        // Number text bindings before adding any shared size binding.
        let rem = window.rem_size();
        resolve_lengths(&mut root, &mut data, rem, rem.0, None)?;
        let mut document = json!({"version":7,"producer":"inuit-gpui"});
        document["root"] = Value::Array(vec![root]);
        Ok(Scene {
            ir: serde_json::to_vec(&document).map_err(|e| e.to_string())?,
            data: serde_json::to_vec(&data).map_err(|e| e.to_string())?,
            clicks,
            keys,
        })
    }
}

impl Scene {
    fn install_routes(&mut self, window: &mut Window, mut held: Option<&mut Press>) {
        // A press survives a redraw while its named div exists, even if it
        // temporarily loses its listener or cannot receive pointer events.
        window.update_tabs(&mut self.keys, |id, parent, clickable| {
            if clickable && let Some(route) = self.clicks.get_mut(id) {
                route.ancestors = parent.cloned();
            }
            if let Some(target) = held.as_mut().and_then(|press| press.targets.get_mut(id)) {
                target.present |= target.ancestors.as_ref() == parent;
            }
        });
    }
}

pub(super) struct Live<T> {
    view: Entity<T>,
    window: Window,
    screen: inuit::ScreenFrames,
    ir: Vec<u8>,
    clicks: HashMap<String, ClickRoute>,
    pressed: Option<Press>,
    deferred: Vec<Input>,
    deferred_repeats: Vec<usize>,
    keys: Keys,
    shift: bool,
    wayland: bool,
    #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
    origin: origin::Keyboard,
    events: Rc<RefCell<Vec<String>>>,
}

struct Target {
    ancestors: Option<Rc<NamedPath>>,
    present: bool,
}

struct Press {
    targets: HashMap<String, Target>,
    scale: f32,
    tracked: bool,
}

// GPUI divs don't occlude each other. Visit later siblings first, then
// their parents, even when an overflowing child misses its parent's bounds.
fn hit_boxes(
    frame: &inuit::Frame<'_>,
    x: f32,
    y: f32,
    wayland: bool,
    keys: Option<&Keys>,
) -> (Vec<String>, Option<FocusHandle>) {
    fn visit(
        frame: &inuit::Frame<'_>,
        i: u32,
        point: (f32, f32),
        keys: Option<&Keys>,
        hits: &mut Vec<String>,
        focus: &mut Option<FocusHandle>,
    ) {
        let node = &frame.screen.nodes[i as usize];
        if node.disabled || node.style.hidden {
            return;
        }
        for child in node.children().rev() {
            visit(frame, child, point, keys, hits, focus);
        }
        let (x, y) = point;
        let contains =
            |r: inuit_core::math::Rect| x >= r.x && x <= r.right() && y >= r.y && y <= r.bottom();
        let layout = &frame.layout.nodes[i as usize];
        if !contains(layout.rect) || !layout.clip.is_none_or(contains) {
            return;
        }
        if focus.is_none()
            && let Some(keys) = keys
        {
            *focus = keys.hit(frame, i).and_then(|k| k.focus.clone());
        }
        if node.is_pressable() {
            hits.push(node.key.to_owned());
        }
    }
    let mut hits = vec![];
    let mut focus = None;
    // GPUI 0.2.2 uses inclusive bounds. Its X11 client divides 16.16
    // coordinates by 65535, putting positive integers just past an edge.
    let (x, y) = if cfg!(target_os = "linux") && !wayland {
        (x * 65536. / 65535., y * 65536. / 65535.)
    } else {
        (x, y)
    };
    if x >= 0. && x < frame.layout.width && y >= 0. && y < frame.layout.height {
        visit(frame, 0, (x, y), keys, &mut hits, &mut focus);
    }
    (hits, focus)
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
            pressed: None,
            deferred: Vec::new(),
            deferred_repeats: Vec::new(),
            keys: scene.keys,
            shift: false,
            wayland: false,
            #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
            origin: origin::Keyboard::default(),
            events,
        })
    }

    fn refresh(&mut self) -> Result<(), String> {
        // Only restore a press after the entire replacement scene was accepted.
        let mut held = self.pressed.take();
        let mut scene = self.view.render_scene(&mut self.window)?;
        if scene.ir != self.ir {
            self.screen.replace_ir(scene.ir.clone(), &scene.data)?;
        } else {
            self.screen.handle().set_data(&scene.data)?;
        }
        // Preparing tabs can change the focused handle shared with the old scene.
        scene.install_routes(&mut self.window, held.as_mut());
        self.ir = scene.ir;
        self.clicks = scene.clicks;
        self.keys = scene.keys;
        // A missing identity cannot be re-armed by a later redraw.
        if let Some(mut press) = held {
            press
                .targets
                .retain(|_, target| std::mem::take(&mut target.present));
            if !press.targets.is_empty() {
                self.pressed = Some(press);
            }
        }
        Ok(())
    }

    fn dispatch_key(&mut self, event: &KeyDownEvent, redraw: &mut bool) -> Result<bool, String> {
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        // A key can move focus away and back before the listener returns.
        self.window.focus_changed = false;
        let routed = self.keys.dispatch(event, &mut self.window, &mut app);
        if app.notified || self.window.focus_changed {
            *redraw |= !self.clicks.is_empty();
            self.refresh()?;
            *redraw |= !self.clicks.is_empty();
        }
        Ok(routed)
    }

    fn dispatch_click<'a>(&mut self, route: impl IntoIterator<Item = &'a str>) -> bool {
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        for key in route {
            let Some(route) = self.clicks.get(key) else {
                break;
            };
            for click in &route.listeners {
                click(&ClickEvent, &mut self.window, &mut app);
            }
            if app.stopped {
                break;
            }
        }
        app.notified
    }

    fn flush_clicks(&mut self, pending: &mut bool) -> Result<(), String> {
        if std::mem::take(pending) {
            self.refresh()?;
            // A second down may already have followed the click that added
            // or removed key routes. Adopt those routes for this new press.
            if let Some(press) = &mut self.pressed {
                press.tracked = !self.keys.is_empty();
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
            if self.pressed.is_some()
                && pending
                    .iter()
                    .any(|item| matches!(item, Input::Hover(None) | Input::FingerScroll { .. }))
            {
                self.pressed = None;
            }
            self.screen
                .frame(width, height, scale, pending, &mut |source| {
                    if self.events.borrow().is_empty() {
                        draw(source);
                    }
                })?;
            if self.events.borrow().is_empty() {
                return Ok(());
            }
            let events = std::mem::take(&mut *self.events.borrow_mut());
            for id in events {
                if self.dispatch_click([id.as_str()]) {
                    self.refresh()?;
                }
            }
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
        self.origin.press(
            self.deferred.len() + index,
            evdev,
            keysym,
            shift,
            pending,
            prefix,
        );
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
        let mut queued = std::mem::take(&mut self.deferred);
        let mut indices = std::mem::take(&mut self.deferred_repeats);
        let (input, repeats) = if queued.is_empty() {
            (input, repeats)
        } else {
            indices.extend(repeats.iter().map(|i| queued.len() + i));
            queued.extend_from_slice(input);
            (queued.as_slice(), indices.as_slice())
        };
        let viewport = size(px(width), px(height));
        if self
            .pressed
            .as_ref()
            .is_some_and(|p| p.tracked && (p.scale != scale || self.window.size != viewport))
        {
            self.pressed = None;
        }
        let mut pending = false;
        let drawn = self.window.size;
        if drawn != viewport {
            self.window.size = viewport;
            // Even an empty scene can gain its first listener on resize.
            if input.iter().any(|e| matches!(e, Input::PressDown(..))) {
                pending = true;
            } else {
                self.refresh()?;
            }
        }
        if !pending
            && self.keys.is_empty()
            && ((self.clicks.is_empty() && self.pressed.is_none())
                || !input.iter().any(|item| {
                    matches!(
                        item,
                        Input::PressDown(..) | Input::PressUp(..) | Input::Tap(..)
                    )
                }))
        {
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
        let mut redraw = false;
        for i in 0..=input.len() {
            #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
            while let Some(prefix) = self.origin.take_prefix(i) {
                redraw |= pending;
                self.flush_clicks(&mut pending)?;
                if start < i {
                    self.screen_frame(width, height, scale, &input[start..i], &mut |_| {})?;
                    start = i;
                }
                self.dispatch_key(&prefix, &mut redraw)?;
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
            if event.is_some() || matches!(item, Input::Tap(..)) {
                redraw |= pending;
                self.flush_clicks(&mut pending)?;
            }
            if (event.is_none() || self.keys.is_empty())
                && !matches!(
                    item,
                    Input::PressDown(..) | Input::PressUp(..) | Input::Tap(..)
                )
            {
                continue;
            }
            // Lay out the queued burst at the viewport of its listeners. A
            // flexible div can move even if the scene itself hasn't changed.
            let (width, height) = if pending {
                (drawn.width.0, drawn.height.0)
            } else {
                (width, height)
            };
            // Earlier clicks can move focus or replace the listeners. Present only
            // the final frame, and never activate an Inuit button with a routed key.
            if start < i {
                self.screen_frame(width, height, scale, &input[start..i], &mut |_| {})?;
                start = i;
            }
            if let Input::PressDown(x, y) | Input::PressUp(x, y) | Input::Tap(x, y) = item {
                let tap = matches!(item, Input::Tap(..));
                let up = matches!(item, Input::PressUp(..));
                // A key can replace the click map. Draw it before letting a
                // physical event use it, preserving order across host batches.
                if redraw && !tap && (!up || self.pressed.is_some()) {
                    self.screen_frame(width, height, scale, &[], draw)?;
                    self.deferred.extend_from_slice(&input[i..]);
                    self.deferred_repeats
                        .extend(repeats.iter().filter_map(|r| r.checked_sub(i)));
                    #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
                    for (index, _) in &mut self.origin.queued {
                        *index -= i;
                    }
                    return Ok(());
                }
                // Drain queued accessibility activations before isolating the
                // native single-target event generated by this pointer input.
                if !self.clicks.is_empty()
                    && (self.screen.needs_frame() || !self.events.borrow().is_empty())
                {
                    self.screen_frame(width, height, scale, &[], &mut |_| {})?;
                }
                let tracked = !self.keys.is_empty();
                let mut hits = vec![];
                let mut target = None;
                let mut presented = false;
                start = i + 1;
                self.screen
                    .show(&input[i..start], width, height, scale, &mut |frame| {
                        if !self.clicks.is_empty() || (!up && tracked) {
                            (hits, target) = hit_boxes(
                                frame,
                                *x,
                                *y,
                                self.wayland,
                                (!up && tracked).then_some(&self.keys),
                            );
                        }
                        target = target.take().filter(|h| !h.is_focused(&self.window));
                        if target.is_none()
                            && !pending
                            && start == last_input
                            && (!(tap || up) || hits.is_empty())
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
                // This isolated input can emit only the native pointer click.
                // Keep the native press state; GPUI routes the click below.
                self.events.borrow_mut().clear();
                if !up {
                    self.pressed = (!hits.is_empty()).then(|| Press {
                        targets: hits
                            .iter()
                            .filter_map(|id| {
                                let route = self.clicks.get(id)?;
                                Some((
                                    id.clone(),
                                    Target {
                                        ancestors: route.ancestors.clone(),
                                        present: false,
                                    },
                                ))
                            })
                            .collect(),
                        scale,
                        tracked,
                    });
                    if let Some(handle) = target {
                        self.window.focus(&handle);
                        // Focus is live, but drawing it must not publish a
                        // replacement requested by an earlier queued click.
                        if !pending {
                            self.refresh()?;
                            // A synthetic tap has no later up event to hit-test
                            // the layout after focus moved.
                            if tap && self.pressed.is_some() {
                                self.screen.show(&[], width, height, scale, &mut |frame| {
                                    hits = hit_boxes(frame, *x, *y, self.wayland, None).0;
                                })?;
                            }
                        }
                    }
                }
                if (tap || up)
                    && let Some(press) = self.pressed.take()
                {
                    hits.retain(|id| {
                        press
                            .targets
                            .get(id)
                            .zip(self.clicks.get(id))
                            .is_some_and(|(target, route)| target.ancestors == route.ancestors)
                    });
                    if self.dispatch_click(hits.iter().map(String::as_str)) {
                        if tap {
                            self.refresh()?;
                        } else {
                            pending = true;
                        }
                    }
                }
                if presented {
                    return Ok(());
                }
                continue;
            }
            // An unfocused Tab must not give an Inuit button a separate focus
            // that Enter or Space can activate behind the view's back.
            if let Some(event) = event
                && (self.dispatch_key(&event, &mut redraw)? || event.keystroke.key == "tab")
            {
                start = i + 1;
            }
        }
        self.flush_clicks(&mut pending)?;
        self.screen_frame(width, height, scale, &input[start..], draw)
    }

    fn needs_frame(&self) -> bool {
        #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
        if !self.origin.queued.is_empty() {
            return true;
        }
        !self.deferred.is_empty() || self.screen.needs_frame()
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
            renamed: bool,
            too_deep: bool,
            log: String,
        }
        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                if std::mem::take(&mut self.too_deep) {
                    return (0..inuit_core::json::MAX_DEPTH)
                        .fold(div(), |child, _| div().child(child));
                }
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
                    .child(
                        div()
                            .id(if self.renamed { "new" } else { "parent" })
                            .child(item("B").tab_index(-1)),
                    )
                    .child(item("C").tab_index(2))
                    .child(item("D").track_focus(&self.skipped).tab_index(1))
                    .child(item("E").tab_index(0))
                    .child(item("F").tab_index(1).tab_stop(false))
                    .child(div().tab_index(-2).on_key_down(|_, _, _| panic!()))
                    .on_key_down(cx.listener(|row, event: &KeyDownEvent, window, cx| {
                        if event.keystroke.key == "r" {
                            row.renamed = true;
                            cx.notify();
                        }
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
            renamed: false,
            too_deep: false,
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
        assert_eq!(send(&[Input::Tap(30., 10.), Input::Text("r".into())]), "B");
        assert_eq!(send(&[Input::Key(Up)]), "");
        // A rejected document must not remove B or change its next tab stop.
        assert_eq!(send(&[Input::Tap(30., 10.)]), "");
        live.view.0.borrow_mut().too_deep = true;
        assert!(live.refresh().is_err());
        live.frame(140., 20., 1., &[Up, Tab, Up].map(Input::Key), &mut |_| {})
            .unwrap();
        assert_eq!(live.view.0.borrow().log, "BBE");
    }

    #[test]
    fn pointer_focus_includes_zero_sized_divs_without_click_listeners() {
        struct Row(FocusHandle, FocusHandle);
        impl Render for Row {
            fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
                div()
                    .size_full()
                    .track_focus(&self.0)
                    .child(div().flex_none().size(px(0.)).track_focus(&self.1))
            }
        }
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Row(cx.focus_handle(), cx.focus_handle()));
        let mut window = Window::new(size(px(20.), px(20.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut live = Live::new(
            inuit::Host::new(font.to_vec(), 0).unwrap(),
            view,
            window,
            scene,
        )
        .unwrap();
        for (input, child) in [
            (PressDown(0., 0.), true),
            (PressUp(1., 1.), true),
            (Input::Tap(1., 1.), false),
            (Input::Tap(0., 0.), true),
        ] {
            live.frame(20., 20., 1., &[input], &mut |_| {}).unwrap();
            let row = live.view.0.borrow();
            assert_eq!(row.1.is_focused(&live.window), child);
            assert_eq!(row.0.is_focused(&live.window), !child);
        }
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
        assert_eq!(live.view.0.borrow().log, "aAR");
        assert!(live.needs_frame());
        live.frame(100., 100., 2., &[], &mut |_| {}).unwrap();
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

    #[test]
    fn held_press_survives_sibling_refreshes_but_not_cancellation() {
        struct Row {
            focus: FocusHandle,
            mode: String,
            clicks: String,
        }
        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let mode = self.mode.clone();
                let id = if mode == "r" { "replacement" } else { "target" };
                let button = div().id(id).size(px(40.));
                let button = match mode.as_str() {
                    "h" => button.hidden(),
                    "i" => button.invisible(),
                    "n" => button,
                    "d" => button.field("disabled", true).on_click(|_, _, _| panic!()),
                    _ => button.on_click(cx.listener(move |v, _, _, _| v.clicks.push_str(&mode))),
                };
                let button = match self.mode.as_str() {
                    "p" => div().id("pa/new").child(button),
                    "b" => div().id("pa").child(div().id("new").child(button)),
                    "u" => div().child(button),
                    _ => button,
                };
                let other = div().size(px(30.)).bg(blue());
                let other = match self.mode.as_str() {
                    "j" => other.invisible(),
                    "k" => other.hidden(),
                    "g" => other.bg(green()),
                    "a" => other.id("target").on_click(|_, _, _| panic!()),
                    _ => other,
                };
                div()
                    .size_full()
                    .flex()
                    .track_focus(&self.focus)
                    .child(button)
                    .child(other)
                    .on_key_down(cx.listener(|v, key: &KeyDownEvent, w, cx| {
                        v.mode = key.keystroke.key.clone();
                        if v.mode == "f" {
                            w.focus(&cx.focus_handle());
                            return;
                        }
                        if v.mode == "s" {
                            w.focus(&v.focus);
                            return;
                        }
                        cx.notify();
                    }))
            }
        }
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Row {
            focus: cx.focus_handle(),
            mode: "v".into(),
            clicks: String::new(),
        });
        let mut window = Window::new(size(px(100.), px(40.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut live = Live::new(
            inuit::Host::new(font.to_vec(), 0).unwrap(),
            view,
            window,
            scene,
        )
        .unwrap();
        let mut send = |w, scale, input: &[Input]| {
            live.frame(w, 40., scale, input, &mut |_| {})?;
            while live.needs_frame() {
                live.frame(w, 40., scale, &[], &mut |_| {})?;
            }
            Ok::<_, String>(std::mem::take(&mut live.view.0.borrow_mut().clicks))
        };
        const DOWN: Input = PressDown(10., 10.);
        const UP: Input = PressUp(10., 10.);
        let key = |s: &str| Input::Text(s.into());
        let mut frame = |input: &[Input]| send(100., 1., input).unwrap();
        assert_eq!(frame(&[DOWN, key("j")]), "");
        assert_eq!(frame(&[key("v"), UP, key("k"), UP]), "v");
        assert_eq!(frame(&[DOWN, key("g"), UP]), "g");
        assert_eq!(frame(&[DOWN, key("u"), UP]), "u");
        assert_eq!(frame(&[key("p"), DOWN, key("b"), UP]), "");
        assert_eq!(frame(&[key("v")]), "");
        for mode in ["h", "i", "n"] {
            assert_eq!(frame(&[DOWN, key(mode), key("v"), UP]), "v", "{mode}");
        }
        assert_eq!(frame(&[DOWN, key("s"), UP]), "v");
        assert_eq!(frame(&[DOWN, key("f"), UP]), "f");
        for mode in ["d", "r"] {
            assert_eq!(frame(&[DOWN, key(mode), key("v"), UP]), "", "{mode}");
        }
        for mode in ["h", "i", "d"] {
            assert_eq!(frame(&[DOWN, key(mode), UP, key("v"), DOWN, UP]), "v");
        }
        assert_eq!(
            frame(&[DOWN, key("j"), Input::Hover(None), key("v"), UP]),
            ""
        );
        assert_eq!(
            frame(&[
                DOWN,
                Input::Drag(80., 10.),
                Input::Drag(10., 10.),
                key("g"),
                UP
            ]),
            "g"
        );
        assert_eq!(
            frame(&[DOWN, key("k"), PressUp(90., 10.), key("v"), UP]),
            ""
        );
        assert_eq!(
            frame(&[DOWN, key("g"), PressDown(90., 10.), key("v"), UP]),
            ""
        );
        assert_eq!(frame(&[DOWN, key("j")]), "");
        assert_eq!(send(101., 1., &[UP]).unwrap(), "");
        assert_eq!(send(101., 1., &[DOWN, key("v")]).unwrap(), "");
        assert_eq!(send(101., 2., &[UP]).unwrap(), "");
        assert!(send(100., 1., &[DOWN, key("a")]).is_err());
        assert_eq!(send(100., 1., &[UP]).unwrap(), "");
    }

    #[test]
    fn first_click_enables_keys_before_the_next_queued_press() {
        struct Row {
            focus: FocusHandle,
            log: String,
        }
        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let mut row = div().size_full().flex();
                if !self.log.is_empty() {
                    row = row.track_focus(&self.focus).on_key_down(cx.listener(
                        |v, key: &KeyDownEvent, _, cx| {
                            v.log.push_str(&key.keystroke.key);
                            cx.notify();
                        },
                    ));
                }
                let changed = self.log.ends_with('g');
                row.child(div().id("stable").size(px(40.)).on_click(cx.listener(
                    move |v, _, w, cx| {
                        if v.log.is_empty() {
                            v.log.push_str("enable ");
                            v.focus.focus(w);
                            cx.notify();
                        } else {
                            v.log.push_str(if changed { " green" } else { " blue" });
                        }
                    },
                )))
                .child(
                    div()
                        .size(px(30.))
                        .bg(if changed { green() } else { blue() }),
                )
            }
        }
        const DOWN: Input = PressDown(10., 10.);
        const UP: Input = PressUp(10., 10.);
        for burst in [false, true] {
            let mut app = App {
                opened: true,
                notified: false,
                stopped: false,
            };
            let view = app.new(|cx| Row {
                focus: cx.focus_handle(),
                log: String::new(),
            });
            let mut window = Window::new(size(px(100.), px(40.)));
            let scene = view.scene(&mut window).unwrap();
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            let host = inuit::Host::new(font.to_vec(), 0).unwrap();
            let mut live = Live::new(host, view, window, scene).unwrap();
            let mut send = |input: &[Input], expected: &str| {
                let mut draws = 0;
                live.frame(100., 40., 1., input, &mut |_| draws += 1)
                    .unwrap();
                assert_eq!(draws, 1);
                if burst && !input.is_empty() {
                    assert!(live.needs_frame());
                    assert_eq!(live.view.0.borrow().log, "enable g");
                    live.frame(100., 40., 1., &[], &mut |_| draws += 1).unwrap();
                    assert_eq!(draws, 2);
                    assert!(!live.needs_frame());
                }
                assert_eq!(live.view.0.borrow().log, expected, "burst={burst}");
            };
            send(&[], "");
            let key = Input::Text("g".into());
            if burst {
                send(&[DOWN, UP, DOWN, key, UP], "enable g green");
            } else {
                send(&[DOWN, UP, DOWN], "enable ");
                send(&[key], "enable g");
                send(&[UP], "enable g green");
            }
        }
    }

    #[test]
    fn removing_key_routes_does_not_cancel_the_next_press_on_resize() {
        struct Button(Option<FocusHandle>, usize);
        impl Render for Button {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let button = div()
                    .id("stable")
                    .size(px(40.))
                    .on_click(cx.listener(|v, _, _, _| v.1 += 1));
                let row = div().size_full().child(button);
                match &self.0 {
                    Some(handle) => row.track_focus(handle).on_key_down(cx.listener(
                        |v, _: &KeyDownEvent, _, cx| {
                            v.0 = None;
                            cx.notify();
                        },
                    )),
                    None => row,
                }
            }
        }
        const DOWN: Input = PressDown(10., 10.);
        const UP: Input = PressUp(10., 10.);
        for queued in [false, true] {
            let mut app = App {
                opened: true,
                notified: false,
                stopped: false,
            };
            let view = app.new(|cx| Button(Some(cx.focus_handle()), 0));
            let mut window = Window::new(size(px(360.), px(140.)));
            let scene = view.scene(&mut window).unwrap();
            let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
            let host = inuit::Host::new(font.to_vec(), 0).unwrap();
            let mut live = Live::new(host, view, window, scene).unwrap();
            let mut send = |width, input: &[Input], clicks| {
                live.frame(width, 140., 1., input, &mut |_| {}).unwrap();
                if live.needs_frame() {
                    live.frame(width, 140., 1., &[], &mut |_| {}).unwrap();
                }
                assert_eq!(live.view.0.borrow().1, clicks, "queued={queued}");
            };
            let key = Input::Text("n".into());
            if queued {
                send(360., &[DOWN, key, UP, DOWN], 1);
            } else {
                send(360., &[DOWN, key], 0);
                send(360., &[UP], 1);
                send(360., &[DOWN], 1);
            }
            send(410., &[], 1);
            send(410., &[UP], 2);
            send(360., &[DOWN], 2);
            send(410., &[UP], 3);
        }
    }

    struct Count(u32);
    impl Render for Count {
        fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().size_full().flex().justify_center().child(
                div()
                    .id("count")
                    .w(px(60.))
                    .h(px(40.))
                    .bg(rgb(0x4080a0))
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
        check_release(false);
        #[cfg(target_os = "linux")]
        check_release(true);
    }

    fn check_release(wayland: bool) {
        use inuit_window::Key;
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut window = Window::new(size(px(100.), px(60.)));
        let view = Entity(Rc::new(RefCell::new(Count(0))));
        let scene = view.scene(&mut window).unwrap();
        let host = inuit::Host::new(font.to_vec(), 0)
            .unwrap()
            .with_rounded_layout();
        let mut live = Live::new(host, view, window, scene).unwrap();
        #[cfg(target_os = "linux")]
        if wayland {
            live.wayland_keyboard();
        }
        let mut frame = |width, input: &[Input], expected: &str| {
            let mut draws = 0;
            live.frame(width, 60., 1., input, &mut |scene| {
                draws += 1;
                assert!(scene.records.iter().any(|r| r.color == 0x4080a0ff));
            })
            .unwrap();
            assert_eq!(draws, 1);
            assert_eq!(live.accessibility()[0].name, expected);
        };
        frame(100., &[], "0");
        frame(100., &[PressDown(50., 20.)], "0");
        frame(100., &[PressUp(95., 20.)], "0");
        frame(100., &[PressDown(50., 20.), PressUp(50., 20.)], "1");
        // A queued click addresses the center before its resize.
        frame(300., &[PressDown(150., 20.), PressUp(150., 20.)], "1");
        frame(300., &[PressDown(50., 20.), PressUp(50., 20.)], "1");
        frame(300., &[PressDown(150., 20.), PressUp(150., 20.)], "2");
        frame(300., &[Input::Key(Key::Tab)], "2");
        frame(300., &[Input::Key(Key::Enter)], "3");
        frame(300., &[Input::Key(Key::Enter)], "4");
        // The centered button rounds from x=20.5 to x=21. GPUI includes
        // both endpoints, but X11 converts positive integers just past them.
        frame(101., &[], "4");
        let inclusive = !cfg!(target_os = "linux") || wayland;
        let mut count = 4;
        for (x, y, hit) in [
            (20.75, 20., false),
            (80.75, 20., true),
            (21., 20., true),
            (81., 20., inclusive),
            (81.25, 20., false),
            (45., 39.75, true),
            (45., 40., inclusive),
            (45., 40.25, false),
            (81., 40., inclusive),
            (81., 40.25, false),
        ] {
            count += u32::from(hit);
            frame(101., &[PressDown(x, y), PressUp(x, y)], &count.to_string());
        }
        assert_eq!(live.accessibility()[0].rect, [21., 0., 60., 40.]);
    }

    #[test]
    fn resize_keeps_the_drawn_listener_until_the_next_frame() {
        struct Row(Vec<Pixels>);
        impl Render for Row {
            fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let width = w.viewport_size().width;
                let row = div().size_full().flex().justify_end();
                if width == px(400.) {
                    return row;
                }
                row.child(
                    div()
                        .id("end")
                        .size(px(60.))
                        .on_click(cx.listener(move |v, _, _, _| v.0.push(width))),
                )
            }
        }
        let view = Entity(Rc::new(RefCell::new(Row(Vec::new()))));
        let mut window = Window::new(size(px(400.), px(140.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let mut live = Live::new(host, view, window, scene).unwrap();
        live.frame(400., 140., 1., &[], &mut |_| {}).unwrap();
        for (width, x, expected) in [
            (360., 330., None),
            (280., 330., Some(px(360.))),
            (280., 240., Some(px(280.))),
        ] {
            let click = [PressDown(x, 20.), PressUp(x, 20.)];
            live.frame(width, 140., 1., &click, &mut |_| {}).unwrap();
            assert_eq!(
                std::mem::take(&mut live.view.0.borrow_mut().0),
                expected.as_slice()
            );
        }
    }

    #[test]
    fn pointer_intersects_hits_in_front_to_back_order() {
        struct Row(FocusHandle, FocusHandle, String);
        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let button = |id: &'static str| {
                    div()
                        .id(id)
                        .flex_none()
                        .size(px(60.))
                        .on_click(cx.listener(move |view, _, _, _| view.2.push_str(id)))
                };
                // The first button overflows a 20px wrapper behind the second.
                div()
                    .id("row")
                    .size_full()
                    .flex()
                    .on_click(cx.listener(|view, _, _, _| view.2.push('r')))
                    .child(
                        div()
                            .flex_none()
                            .w(px(20.))
                            .child(button("a").track_focus(&self.0)),
                    )
                    .child(button("b").track_focus(&self.1))
            }
        }
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Row(cx.focus_handle(), cx.focus_handle(), String::new()));
        let mut window = Window::new(size(px(100.), px(60.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut live = Live::new(
            inuit::Host::new(font.to_vec(), 0).unwrap(),
            view,
            window,
            scene,
        )
        .unwrap();
        let mut frame = |width, input: &[Input], expected: &str| {
            let mut draws = 0;
            live.frame(width, 60., 1., input, &mut |_| draws += 1)
                .unwrap();
            assert_eq!(draws, 1);
            let mut view = live.view.0.borrow_mut();
            assert_eq!(view.2, expected);
            view.2.clear();
            view.1.is_focused(&live.window)
        };
        assert!(frame(100., &[Input::Tap(30., 10.)], "bar"));
        assert!(frame(100., &[PressDown(30., 10.), PressUp(10., 10.)], "ar"));
        assert!(!frame(100., &[PressDown(10., 10.), PressUp(70., 10.)], "r"));
        frame(100., &[PressDown(30., 10.), Input::Drag(90., 10.)], "");
        frame(100., &[PressUp(30., 10.)], "bar");
        frame(
            100.,
            &[PressDown(30., 10.), Input::Hover(None), PressUp(30., 10.)],
            "",
        );
        frame(100., &[PressDown(30., 10.)], "");
        frame(110., &[PressUp(30., 10.)], "");
    }

    #[test]
    fn passive_overflow_does_not_extend_the_listeners_hitbox() {
        #[derive(Default)]
        struct Panel(Vec<&'static str>);
        impl Render for Panel {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let parent = div()
                    .id("parent")
                    .flex_none()
                    .w(px(0.))
                    .h(px(18.))
                    .on_click(cx.listener(|view, _, _, _| view.0.push("parent")))
                    .child(div().flex_none().size(px(12.)));
                div()
                    .id("outer")
                    .size_full()
                    .flex()
                    .flex_row()
                    .on_click(cx.listener(|view, _, _, _| view.0.push("outer")))
                    .child(parent)
            }
        }
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut window = Window::new(size(px(60.), px(40.)));
        let view = Entity(Rc::new(RefCell::new(Panel::default())));
        let scene = view.scene(&mut window).unwrap();
        let host = inuit::Host::new(font.to_vec(), 0)
            .unwrap()
            .with_device_layout();
        let mut live = Live::new(host, view, window, scene).unwrap();
        let input = [
            Input::Tap(0., 5.),
            Input::Tap(5., 5.),
            PressDown(5., 0.),
            PressUp(5., 0.),
        ];
        live.frame(60., 40., 1., &input, &mut |_| {}).unwrap();
        assert_eq!(
            live.view.0.borrow().0,
            ["parent", "outer", "outer", "outer"]
        );
    }

    #[test]
    fn clicks_finish_each_div_before_bubbling_and_refresh_between_events() {
        #[derive(Default)]
        struct Panel {
            revision: usize,
            log: Vec<(&'static str, usize, usize)>,
        }
        impl Render for Panel {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let revision = self.revision;
                let record = |name| {
                    cx.listener(move |view, _, _, _| {
                        view.log.push((name, revision, view.revision));
                    })
                };
                let child = div()
                    .id("child")
                    .flex_none()
                    .w(px(60.))
                    .h(px(40.))
                    .on_click(cx.listener(move |view, _, _, cx| {
                        view.revision += 1;
                        if revision == 1 {
                            cx.stop_propagation();
                        }
                        cx.notify();
                    }))
                    .on_click(record("second"));
                let parent = div().id("parent").size(px(30.)).on_click(record("parent"));
                div()
                    .id("root")
                    .size_full()
                    .on_click(record("root"))
                    .child(parent.child(div().size_full().child(child)))
            }
        }
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let mut window = Window::new(size(px(60.), px(40.)));
        let view = Entity(Rc::new(RefCell::new(Panel::default())));
        let scene = view.scene(&mut window).unwrap();
        let host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let mut live = Live::new(host, view, window, scene).unwrap();
        live.frame(
            60.,
            40.,
            1.,
            &[
                Input::Tap(20., 10.),
                Input::Tap(20., 10.),
                // The child overflows its parent, but not the root.
                PressDown(40., 10.),
                PressUp(20., 10.),
                // A second mouse click before drawing keeps the same snapshot.
                PressDown(20., 10.),
                PressUp(40., 10.),
            ],
            &mut |_| {},
        )
        .unwrap();
        live.frame(
            60.,
            40.,
            1.,
            &[PressDown(20., 10.), PressUp(40., 10.)],
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(
            live.view.0.borrow().log,
            [
                ("second", 0, 1),
                ("parent", 0, 1),
                ("root", 0, 1),
                ("second", 1, 2),
                ("second", 2, 3),
                ("root", 2, 3),
                ("second", 2, 4),
                ("root", 2, 4),
                ("second", 4, 5),
                ("root", 4, 5),
            ]
        );
    }

    #[test]
    fn focusing_the_second_click_keeps_the_drawn_listener() {
        struct Row(FocusHandle, bool, Vec<(bool, bool, bool)>);
        impl Render for Row {
            fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let changed = self.1;
                div()
                    .flex()
                    .size_full()
                    .child(
                        div()
                            .id("start")
                            .size(px(40.))
                            .on_click(cx.listener(|v, _, _, cx| {
                                v.1 = true;
                                cx.notify();
                            })),
                    )
                    .child(
                        div()
                            .id(if changed { "new" } else { "old" })
                            .track_focus(&self.0)
                            .size(px(40.))
                            .on_click(cx.listener(move |v, _, w, _| {
                                v.2.push((changed, v.1, v.0.is_focused(w)));
                            })),
                    )
            }
        }
        let mut app = App {
            opened: true,
            notified: false,
            stopped: false,
        };
        let view = app.new(|cx| Row(cx.focus_handle(), false, Vec::new()));
        let mut window = Window::new(size(px(100.), px(40.)));
        let scene = view.scene(&mut window).unwrap();
        let font = include_bytes!("../../../examples/fonts/Geist-Regular.ttf");
        let host = inuit::Host::new(font.to_vec(), 0).unwrap();
        let mut live = Live::new(host, view, window, scene).unwrap();
        let clicks = [
            PressDown(10., 10.),
            PressUp(10., 10.),
            PressDown(50., 10.),
            PressUp(50., 10.),
        ];
        live.frame(100., 40., 1., &clicks, &mut |_| {}).unwrap();
        live.frame(100., 40., 1., &clicks[2..], &mut |_| {})
            .unwrap();
        assert_eq!(
            live.view.0.borrow().2,
            [(false, true, true), (true, true, true)]
        );
        // Synthetic taps are discrete actions. The first publishes the new
        // listener before the second, even when both arrive in one call.
        live.view.0.borrow_mut().1 = false;
        live.window.focus = None;
        live.refresh().unwrap();
        live.frame(
            100.,
            40.,
            1.,
            &[Input::Tap(10., 10.), Input::Tap(50., 10.)],
            &mut |_| {},
        )
        .unwrap();
        assert_eq!(live.view.0.borrow().2[2], (true, true, true));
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
        assert_eq!(frame(&mut live, &[Input::Tap(30., 20.)]), ["Open"]);
        // The second click lands where Extra will appear, before it is drawn.
        assert_eq!(
            frame(
                &mut live,
                &[
                    PressDown(30., 20.),
                    PressUp(30., 20.),
                    PressDown(110., 20.),
                    PressUp(110., 20.),
                ]
            ),
            ["Close", "Extra"]
        );
    }
}
