//! Single-window GPUI source compatibility. See the README for the supported lifecycle.
use serde_json::{Value, json};
use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
};

mod keys;
mod live;
use keys::Keys;
pub use keys::{FocusHandle, KeyDownEvent, Keystroke, Modifiers};

pub mod prelude {
    pub use crate::{AppContext, IntoElement, Render};
}

pub type SharedString = std::sync::Arc<str>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pixels(pub f32);
pub const fn px(value: f32) -> Pixels {
    Pixels(value)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rems(pub f32);
pub const fn rems(value: f32) -> Rems {
    Rems(value)
}

#[derive(Clone, Copy)]
pub enum AbsoluteLength {
    Pixels(Pixels),
    Rems(Rems),
}
impl From<Pixels> for AbsoluteLength {
    fn from(value: Pixels) -> Self {
        Self::Pixels(value)
    }
}
impl From<Rems> for AbsoluteLength {
    fn from(value: Rems) -> Self {
        Self::Rems(value)
    }
}

#[derive(Clone, Copy)]
pub enum DefiniteLength {
    Absolute(AbsoluteLength),
    Fraction(f32),
}
impl From<Pixels> for DefiniteLength {
    fn from(value: Pixels) -> Self {
        Self::Absolute(value.into())
    }
}
impl From<Rems> for DefiniteLength {
    fn from(value: Rems) -> Self {
        Self::Absolute(value.into())
    }
}
impl From<AbsoluteLength> for DefiniteLength {
    fn from(value: AbsoluteLength) -> Self {
        Self::Absolute(value)
    }
}
pub const fn relative(fraction: f32) -> DefiniteLength {
    DefiniteLength::Fraction(fraction)
}
const PHI: f32 = 1.618_034;
pub fn phi() -> DefiniteLength {
    relative(PHI)
}

#[derive(Clone, Copy, Debug, PartialEq, PartialOrd)]
pub struct FontWeight(pub f32);
impl From<f32> for FontWeight {
    fn from(value: f32) -> Self {
        Self(value)
    }
}
impl Default for FontWeight {
    fn default() -> Self {
        Self::NORMAL
    }
}
impl FontWeight {
    pub const THIN: Self = Self(100.);
    pub const EXTRA_LIGHT: Self = Self(200.);
    pub const LIGHT: Self = Self(300.);
    pub const NORMAL: Self = Self(400.);
    pub const MEDIUM: Self = Self(500.);
    pub const SEMIBOLD: Self = Self(600.);
    pub const BOLD: Self = Self(700.);
    pub const EXTRA_BOLD: Self = Self(800.);
    pub const BLACK: Self = Self(900.);
    pub const ALL: [Self; 9] = [
        Self::THIN,
        Self::EXTRA_LIGHT,
        Self::LIGHT,
        Self::NORMAL,
        Self::MEDIUM,
        Self::SEMIBOLD,
        Self::BOLD,
        Self::EXTRA_BOLD,
        Self::BLACK,
    ];
}

// The window's rem size can change during render, after children are built.
fn length(value: impl Into<AbsoluteLength>) -> Value {
    match value.into() {
        AbsoluteLength::Pixels(px) => px.0.into(),
        AbsoluteLength::Rems(rem) => json!({"rem":rem.0}),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Size<T> {
    pub width: T,
    pub height: T,
}
pub fn size<T>(width: T, height: T) -> Size<T> {
    Size { width, height }
}

pub struct Bounds<T> {
    pub size: Size<T>,
}
impl Bounds<Pixels> {
    pub fn centered(_: Option<()>, size: Size<Pixels>, _: &App) -> Self {
        Self { size }
    }
}
pub enum WindowBounds {
    Windowed(Bounds<Pixels>),
}
#[derive(Default)]
pub struct WindowOptions {
    pub window_bounds: Option<WindowBounds>,
    pub titlebar: Option<TitlebarOptions>,
}
#[derive(Default)]
pub struct TitlebarOptions {
    pub title: Option<SharedString>,
}
pub struct Window {
    size: Size<Pixels>,
    viewport_read: Cell<bool>,
    rem_size: Pixels,
    focus: Option<FocusHandle>,
    tabs: Vec<FocusHandle>,
}
impl Window {
    fn new(size: Size<Pixels>) -> Self {
        Self {
            size,
            viewport_read: Cell::new(false),
            rem_size: px(16.),
            focus: None,
            tabs: Vec::new(),
        }
    }

    pub fn rem_size(&self) -> Pixels {
        self.rem_size
    }
    pub fn set_rem_size(&mut self, size: impl Into<Pixels>) {
        self.rem_size = size.into();
    }
    pub fn viewport_size(&self) -> Size<Pixels> {
        self.viewport_read.set(true);
        self.size
    }
}

pub struct ClickEvent;
type Click = Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>;
pub struct Context<T> {
    view: Weak<RefCell<T>>,
    notified: bool,
    stopped: bool,
}
impl<T: 'static> Context<T> {
    pub fn notify(&mut self) {
        self.notified = true;
    }
    pub fn listener<E: 'static>(
        &self,
        f: impl Fn(&mut T, &E, &mut Window, &mut Context<T>) + 'static,
    ) -> impl Fn(&E, &mut Window, &mut App) + 'static {
        let view = self.view.clone();
        move |event, window, app| {
            if let Some(entity) = view.upgrade() {
                let mut cx = Context {
                    view: view.clone(),
                    notified: false,
                    stopped: false,
                };
                f(&mut entity.borrow_mut(), event, window, &mut cx);
                app.notified |= cx.notified;
                app.stopped |= cx.stopped;
            }
        }
    }
}
pub struct Entity<T>(Rc<RefCell<T>>);
pub trait Render: Sized {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement;
}

#[derive(Default)]
pub struct Application;
impl Application {
    pub fn new() -> Self {
        Self
    }
    pub fn run(self, launch: impl FnOnce(&mut App)) {
        let mut app = App {
            opened: false,
            notified: false,
            stopped: false,
        };
        launch(&mut app);
    }
}
pub struct App {
    opened: bool,
    notified: bool,
    stopped: bool,
}
pub trait AppContext {
    fn new<T>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Entity<T>;
}
impl AppContext for App {
    fn new<T>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Entity<T> {
        Entity(Rc::new_cyclic(|view| {
            RefCell::new(build(&mut Context {
                view: view.clone(),
                notified: false,
                stopped: false,
            }))
        }))
    }
}
impl App {
    /// The desktop host owns foreground activation.
    pub fn activate(&mut self, _ignoring_other_apps: bool) {}

    /// Draw once to INUIT_GPUI_PNG, or block until the native window closes.
    pub fn open_window<T: Render + 'static>(
        &mut self,
        options: WindowOptions,
        build: impl FnOnce(&mut Window, &mut App) -> Entity<T>,
    ) -> Result<(), String> {
        if self.opened {
            return Err("only one window is supported".into());
        }
        let viewport = match options.window_bounds {
            Some(WindowBounds::Windowed(bounds)) => bounds.size,
            None => size(px(800.), px(600.)),
        };
        let (w, h) = (viewport.width.0.round(), viewport.height.0.round());
        if !inuit::valid_size(w, h, 1.) {
            return Err("invalid window size".into());
        }
        self.opened = true;
        let mut window = Window::new(viewport);
        let view = build(&mut window, self);
        // Only render runs again on resize, not the one-time builder.
        window.viewport_read.set(false);
        let scene = view.scene(&mut window)?;
        let (font, index) = match std::env::var_os("INUIT_GPUI_FONT") {
            Some(path) => (
                std::fs::read(path).map_err(|e| format!("INUIT_GPUI_FONT: {e}"))?,
                0,
            ),
            None => inuit::system_font().or_else(|_| {
                [
                    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
                    "/usr/share/fonts/dejavu-sans-fonts/DejaVuSans.ttf",
                    r"C:\Windows\Fonts\segoeui.ttf",
                ]
                .into_iter()
                .find_map(|path| std::fs::read(path).ok())
                .map(|font| (font, 0))
                .ok_or("set INUIT_GPUI_FONT to a TrueType or OpenType file")
            })?,
        };
        let host = inuit::Host::new(font, index)?
            .with_device_layout()
            .with_aligned_baselines();
        #[cfg(feature = "quarter-pixel-text")]
        let host = host.with_quarter_pixel_text();
        #[cfg(feature = "gpui-wrap")]
        let host = host.with_gpui_wrapping();
        let mut host = host;
        if let Some(path) = std::env::var_os("INUIT_GPUI_PNG") {
            let frame = host
                .frame(&scene.ir, &scene.data, w, h, 1.)
                .map_err(|e| e.to_string())?;
            let png = inuit::png_bytes(w as u32, h as u32, &inuit::software(&frame));
            return std::fs::write(path, png).map_err(|e| e.to_string());
        }
        #[cfg(any(target_os = "linux", target_os = "macos", windows))]
        {
            let title = options
                .titlebar
                .and_then(|bar| bar.title)
                .map_or_else(|| "Inuit".into(), |s| s.to_string());
            if scene.clicks.is_empty() && scene.keys.is_empty() && !window.viewport_read.get() {
                return inuit::show_in_window(host, scene.ir, scene.data, (w, h), title);
            }
            let live = live::Live::new(host, view, window, scene)?;
            #[cfg(not(all(target_os = "linux", feature = "linux-key-origin")))]
            use inuit_window::show;
            #[cfg(all(target_os = "linux", feature = "linux-key-origin"))]
            use inuit_window::show_with_origin as show;
            show(
                inuit_window::Options {
                    size: (w, h),
                    title,
                },
                Box::new(live),
            )
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        Err("set INUIT_GPUI_PNG on non-desktop targets".into())
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgba(color: u32) -> Rgba {
    let [r, g, b, a] = color.to_be_bytes();
    Rgba {
        r: r as f32 / 255.,
        g: g as f32 / 255.,
        b: b as f32 / 255.,
        a: a as f32 / 255.,
    }
}
pub const fn rgb(color: u32) -> Rgba {
    rgba(color << 8 | 255)
}

impl From<Rgba> for u32 {
    fn from(Rgba { r, g, b, a }: Rgba) -> Self {
        u32::from_be_bytes([r, g, b, a].map(|v| (v * 255.) as u8))
    }
}

impl Rgba {
    fn paint(self) -> String {
        // GPUI's integer conversion truncates. Round instead at the View IR boundary.
        let bytes = [self.r, self.g, self.b, self.a].map(|v| (v * 255.).round() as u8);
        format!("#{:08x}", u32::from_be_bytes(bytes))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Hsla {
    pub h: f32,
    pub s: f32,
    pub l: f32,
    pub a: f32,
}

/// Hue is a fraction of one turn. GPUI clamps all four inputs, including hue.
pub fn hsla(h: f32, s: f32, l: f32, a: f32) -> Hsla {
    let [h, s, l, a] = [h, s, l, a].map(|v| v.clamp(0., 1.));
    Hsla { h, s, l, a }
}

impl Hsla {
    pub fn alpha(&self, a: f32) -> Self {
        Self {
            a: a.clamp(0., 1.),
            ..*self
        }
    }

    pub fn opacity(&self, factor: f32) -> Self {
        Self {
            a: self.a * factor.clamp(0., 1.),
            ..*self
        }
    }

    pub fn to_rgb(self) -> Rgba {
        self.into()
    }
}

impl From<Hsla> for Rgba {
    fn from(Hsla { h, s, l, a }: Hsla) -> Self {
        let sector = h * 6.;
        let chroma = s * (1. - (2. * l - 1.).abs());
        let low = l - chroma * 0.5;
        let high = low + chroma;
        let mid = low + chroma * (1. - (sector % 2. - 1.).abs());
        let channels = match sector.floor() as i32 {
            0 | 6 => [high, mid, low],
            1 => [mid, high, low],
            2 => [low, high, mid],
            3 => [low, mid, high],
            4 => [mid, low, high],
            _ => [high, low, mid],
        };
        let [r, g, b] = channels.map(|v| v.clamp(0., 1.));
        Self { r, g, b, a }
    }
}

impl From<Rgba> for Hsla {
    fn from(Rgba { r, g, b, a }: Rgba) -> Self {
        let high = r.max(g).max(b);
        let low = r.min(g).min(b);
        let l = (high + low) * 0.5;
        let range = high - low;
        if range == 0. {
            return Self { h: 0., s: 0., l, a };
        }
        let sector = if high == r {
            ((g - b) / range).rem_euclid(6.)
        } else if high == g {
            2. + (b - r) / range
        } else {
            4. + (r - g) / range
        };
        let s = if l == 0. || l == 1. {
            0.
        } else {
            range / (2. * l.min(1. - l))
        };
        Self {
            h: sector / 6.,
            s,
            l,
            a,
        }
    }
}

pub fn red() -> Rgba {
    rgb(0xff0000)
}
pub fn green() -> Rgba {
    rgb(0x008000)
}
pub fn blue() -> Rgba {
    rgb(0x0000ff)
}
pub fn yellow() -> Rgba {
    rgb(0xffff00)
}
pub fn white() -> Rgba {
    rgb(0xffffff)
}
pub fn black() -> Rgba {
    rgb(0)
}

pub struct AnyElement(Option<Value>, Vec<(String, Vec<Click>)>, Keys);
pub trait IntoElement {
    fn into_element(self) -> AnyElement;
}
impl IntoElement for AnyElement {
    fn into_element(self) -> AnyElement {
        self
    }
}
impl IntoElement for &str {
    fn into_element(self) -> AnyElement {
        AnyElement(
            Some(json!({"kind":"text", "content":self, "style":{"classes":["zero-width-ink"]}})),
            vec![],
            Keys::default(),
        )
    }
}
impl IntoElement for String {
    fn into_element(self) -> AnyElement {
        self.as_str().into_element()
    }
}
impl IntoElement for SharedString {
    fn into_element(self) -> AnyElement {
        self.as_ref().into_element()
    }
}

pub struct Div {
    node: Value,
    hidden: bool,
    children: Vec<Value>,
    clicks: Vec<(String, Vec<Click>)>,
    listeners: Vec<Click>,
    keys: Keys,
    tab: Option<(isize, bool)>,
}
pub fn div() -> Div {
    Div {
        node: json!({"kind":"stack", "style":{"flexShrink":1}}),
        hidden: false,
        children: vec![],
        clicks: vec![],
        listeners: vec![],
        keys: Keys::default(),
        tab: None,
    }
}
impl IntoElement for Div {
    fn into_element(mut self) -> AnyElement {
        if let Some((index, stop)) = self.tab
            && let Some(id) = self.node["style"]["id"].as_str()
        {
            self.keys.index_div(id, index, stop);
        }
        if self.hidden {
            // GPUI registers the div itself but skips its children in prepaint.
            self.keys.children.clear();
            return AnyElement(None, vec![], self.keys);
        }
        if self.node.get("axis").is_none() {
            self.node["axis"] = "column".into();
        }
        if !self.listeners.is_empty() {
            let id = self.node["style"]["id"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            self.clicks.push((id, self.listeners));
            self.node["kind"] = "button".into();
            self.node["onClick"] = "click".into();
            // A clickable div keeps its own styling rather than Inuit button defaults.
            let style = self.node["style"].as_object_mut().unwrap();
            style.entry("cornerRadius").or_insert(0.into());
            style.entry("backgroundColor").or_insert("#00000000".into());
            if !style.keys().any(|key| key.starts_with("padding")) {
                style.insert("padding".into(), 0.into());
            }
            if self.node.get("alignItems").is_none() {
                self.node["alignItems"] = "stretch".into();
            }
        }
        self.node["children"] = Value::Array(self.children);
        if self.keys.invisible {
            self.node["style"]["opacity"] = 0.into();
            suppress_interaction(&mut self.node);
            self.clicks.clear();
        }
        AnyElement(Some(self.node), self.clicks, self.keys)
    }
}

// Keep the layout, but neither expose text to readers nor intercept a
// press meant for the nearest visible clickable ancestor.
fn suppress_interaction(node: &mut Value) {
    if node["kind"] == "text" {
        node["_gpuiLayoutOnly"] = true.into();
        return;
    }
    if node["kind"] == "button" {
        node["kind"] = "stack".into();
        node.as_object_mut().unwrap().remove("onClick");
    }
    if let Some(children) = node.get_mut("children").and_then(Value::as_array_mut) {
        children.iter_mut().for_each(suppress_interaction);
    }
}

macro_rules! presets {
    ($($name:ident => $method:ident($value:expr)),+ $(,)?) => {
        $(pub fn $name(self) -> Self { self.$method($value) })+
    };
}
impl Div {
    pub fn id(self, id: impl Into<SharedString>) -> Self {
        self.style("id", id.into().as_ref())
    }
    pub fn on_click(
        mut self,
        click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.listeners.push(Box::new(click));
        self
    }
    pub fn child(mut self, child: impl IntoElement) -> Self {
        let AnyElement(node, clicks, keys) = child.into_element();
        self.clicks.extend(clicks);
        if !keys.is_empty() {
            let slot = node.as_ref().map(|_| self.children.len());
            self.keys.children.push((slot, keys));
        }
        self.children.extend(node);
        self
    }
    pub fn children(self, children: impl IntoIterator<Item = impl IntoElement>) -> Self {
        children.into_iter().fold(self, Self::child)
    }
    fn field(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.node[key] = value.into();
        self
    }
    fn style(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.node["style"][key] = value.into();
        self
    }
    pub fn hidden(mut self) -> Self {
        self.hidden = true;
        self
    }
    pub fn invisible(mut self) -> Self {
        self.keys.invisible = true;
        self
    }
    pub fn visible(mut self) -> Self {
        self.keys.invisible = false;
        self
    }
    pub fn flex(mut self) -> Self {
        self.hidden = false;
        if self.node.get("axis").is_some() {
            self
        } else {
            self.flex_row()
        }
    }
    pub fn flex_row(self) -> Self {
        self.field("axis", "row")
    }
    pub fn flex_col(self) -> Self {
        self.field("axis", "column")
    }
    pub fn flex_1(self) -> Self {
        self.style("flexGrow", 1).style("flexShrink", 1).style("flexBasis", "0%")
    }
    pub fn flex_none(self) -> Self {
        self.style("flexGrow", 0).style("flexShrink", 0).style("flexBasis", "auto")
    }
    pub fn items_center(self) -> Self {
        self.field("alignItems", "center")
    }
    pub fn items_start(self) -> Self {
        self.field("alignItems", "start")
    }
    pub fn items_end(self) -> Self {
        self.field("alignItems", "end")
    }
    pub fn justify_center(self) -> Self {
        self.field("justifyContent", "center")
    }
    pub fn justify_between(self) -> Self {
        self.field("justifyContent", "between")
    }
    pub fn justify_end(self) -> Self {
        self.field("justifyContent", "end")
    }
    pub fn gap(self, n: impl Into<AbsoluteLength>) -> Self {
        self.field("spacing", length(n))
    }
    // Write each edge in call order, independent of JSON field order.
    pub fn p(self, n: impl Into<AbsoluteLength>) -> Self {
        let n = n.into();
        self.px(n).py(n)
    }
    pub fn px(self, n: impl Into<AbsoluteLength>) -> Self {
        let n = n.into();
        self.pl(n).pr(n)
    }
    pub fn py(self, n: impl Into<AbsoluteLength>) -> Self {
        let n = n.into();
        self.pt(n).pb(n)
    }
    pub fn pl(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("paddingLeft", length(n))
    }
    pub fn pr(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("paddingRight", length(n))
    }
    pub fn pt(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("paddingTop", length(n))
    }
    pub fn pb(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("paddingBottom", length(n))
    }
    pub fn m(self, n: impl Into<AbsoluteLength>) -> Self {
        let n = n.into();
        self.mx(n).my(n)
    }
    pub fn mx(self, n: impl Into<AbsoluteLength>) -> Self {
        let n = n.into();
        self.ml(n).mr(n)
    }
    pub fn my(self, n: impl Into<AbsoluteLength>) -> Self {
        let n = n.into();
        self.mt(n).mb(n)
    }
    pub fn ml(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("marginLeft", length(n))
    }
    pub fn mr(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("marginRight", length(n))
    }
    pub fn mt(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("marginTop", length(n))
    }
    pub fn mb(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("marginBottom", length(n))
    }
    pub fn w(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("width", length(n))
    }
    pub fn min_w(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("minWidth", length(n))
    }
    pub fn h(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("height", length(n))
    }
    pub fn size(self, n: impl Into<AbsoluteLength>) -> Self {
        let n = n.into();
        self.w(n).h(n)
    }
    pub fn bg(self, c: impl Into<Rgba>) -> Self {
        self.style("backgroundColor", c.into().paint())
    }
    pub fn text_color(self, c: impl Into<Rgba>) -> Self {
        self.style("foregroundColor", c.into().paint())
    }
    pub fn text_size(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("fontSize", length(n))
    }
    pub fn font_weight(self, weight: FontWeight) -> Self {
        self.style("fontWeight", weight.0)
    }
    pub fn line_height(self, height: impl Into<DefiniteLength>) -> Self {
        self.style(
            "lineHeight",
            match height.into() {
                DefiniteLength::Absolute(n) => length(n),
                DefiniteLength::Fraction(n) => json!({"fraction": n}),
            },
        )
    }
    pub fn border_color(self, c: impl Into<Rgba>) -> Self {
        self.style("borderColor", c.into().paint())
    }
    pub fn border(self, n: Pixels) -> Self {
        self.style("borderWidth", n.0)
    }
    pub fn border_dashed(self) -> Self {
        self.style("classes", json!(["border-dashed"]))
    }
    pub fn rounded(self, n: impl Into<AbsoluteLength>) -> Self {
        self.style("cornerRadius", length(n))
    }
    pub fn shadow_lg(self) -> Self {
        self.style("shadowRadius", 15)
            .style("shadowOffsetY", 10)
            .style("shadowColor", "#0000001a")
    }
    presets! {
        gap_1 => gap(rems(0.25)), gap_2 => gap(rems(0.5)), gap_3 => gap(rems(0.75)), gap_4 => gap(rems(1.)), gap_6 => gap(rems(1.5)),
        p_1 => p(rems(0.25)), p_2 => p(rems(0.5)), p_3 => p(rems(0.75)), p_4 => p(rems(1.)), p_6 => p(rems(1.5)), p_8 => p(rems(2.)),
        px_2 => px(rems(0.5)), px_4 => px(rems(1.)), py_1 => py(rems(0.25)), py_2 => py(rems(0.5)),
        w_full => w(px(-1.)), h_full => h(px(-1.)), size_full => size(px(-1.)),
        size_4 => size(rems(1.)), size_6 => size(rems(1.5)), size_8 => size(rems(2.)), size_10 => size(rems(2.5)),
        text_xs => text_size(rems(0.75)), text_sm => text_size(rems(0.875)), text_base => text_size(rems(1.)),
        text_lg => text_size(rems(1.125)), text_xl => text_size(rems(1.25)), text_2xl => text_size(rems(1.5)),
        border_1 => border(px(1.)), border_2 => border(px(2.)), rounded_sm => rounded(rems(0.25)),
        rounded_md => rounded(rems(0.375)), rounded_lg => rounded(rems(0.5)), rounded_xl => rounded(rems(0.75)),
    }
}
