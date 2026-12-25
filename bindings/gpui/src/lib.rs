//! Static GPUI source compatibility. See the README for the supported lifecycle.
use serde_json::{Value, json};
use std::marker::PhantomData;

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
}
impl Window {
    pub fn viewport_size(&self) -> Size<Pixels> {
        self.size
    }
}

pub struct Context<T>(PhantomData<T>);
pub struct Entity<T>(T);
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
        let mut app = App { opened: false };
        launch(&mut app);
    }
}
pub struct App {
    opened: bool,
}
pub trait AppContext {
    fn new<T>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Entity<T>;
}
impl AppContext for App {
    fn new<T>(&mut self, build: impl FnOnce(&mut Context<T>) -> T) -> Entity<T> {
        Entity(build(&mut Context(PhantomData)))
    }
}
impl App {
    /// The desktop host owns foreground activation.
    pub fn activate(&mut self, _ignoring_other_apps: bool) {}

    /// Draw once to INUIT_GPUI_PNG, or block until the native window closes.
    pub fn open_window<T: Render>(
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
        let mut window = Window { size: viewport };
        let mut view = build(&mut window, self).0;
        let root = view
            .render(&mut window, &mut Context(PhantomData))
            .into_element();
        let ir = serde_json::to_vec(&json!({"version":7, "root":[root.0]}))
            .map_err(|e| e.to_string())?;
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
        let mut host = inuit::Host::new(font, index)?;
        if let Some(path) = std::env::var_os("INUIT_GPUI_PNG") {
            let frame = host
                .frame(&ir, b"{}", w, h, 1.)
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
            inuit::show_in_window(host, ir, b"{}".to_vec(), (w, h), title)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", windows)))]
        Err("set INUIT_GPUI_PNG on non-desktop targets".into())
    }
}

#[derive(Clone, Copy)]
pub struct Rgba(u32);
pub const fn rgba(color: u32) -> Rgba {
    Rgba(color)
}
pub const fn rgb(color: u32) -> Rgba {
    rgba(color << 8 | 255)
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

pub struct AnyElement(Value);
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
        AnyElement(json!({"kind":"text", "content":self}))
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
    children: Vec<Value>,
}
pub fn div() -> Div {
    Div {
        node: json!({"kind":"stack", "style":{}}),
        children: vec![],
    }
}
impl IntoElement for Div {
    fn into_element(mut self) -> AnyElement {
        if self.node.get("axis").is_none() {
            self.node["axis"] = "column".into();
        }
        self.node["children"] = Value::Array(self.children);
        AnyElement(self.node)
    }
}

macro_rules! presets {
    ($($name:ident => $method:ident($value:expr)),+ $(,)?) => {
        $(pub fn $name(self) -> Self { self.$method($value) })+
    };
}
impl Div {
    pub fn child(mut self, child: impl IntoElement) -> Self {
        self.children.push(child.into_element().0);
        self
    }
    pub fn children(mut self, children: impl IntoIterator<Item = impl IntoElement>) -> Self {
        self.children
            .extend(children.into_iter().map(|child| child.into_element().0));
        self
    }
    fn field(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.node[key] = value.into();
        self
    }
    fn style(mut self, key: &str, value: impl Into<Value>) -> Self {
        self.node["style"][key] = value.into();
        self
    }
    pub fn flex(self) -> Self {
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
        self.style("flexGrow", 1)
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
    pub fn gap(self, n: Pixels) -> Self {
        self.field("spacing", n.0)
    }
    pub fn p(self, n: Pixels) -> Self {
        self.style("padding", n.0)
    }
    pub fn px(self, n: Pixels) -> Self {
        self.style("paddingHorizontal", n.0)
    }
    pub fn py(self, n: Pixels) -> Self {
        self.style("paddingVertical", n.0)
    }
    pub fn w(self, n: Pixels) -> Self {
        self.style("width", n.0)
    }
    pub fn h(self, n: Pixels) -> Self {
        self.style("height", n.0)
    }
    pub fn size(self, n: Pixels) -> Self {
        self.w(n).h(n)
    }
    pub fn bg(self, c: Rgba) -> Self {
        self.style("backgroundColor", format!("#{:08x}", c.0))
    }
    pub fn text_color(self, c: Rgba) -> Self {
        self.style("foregroundColor", format!("#{:08x}", c.0))
    }
    pub fn text_size(self, n: Pixels) -> Self {
        self.style("fontSize", n.0)
    }
    pub fn border_color(self, c: Rgba) -> Self {
        self.style("borderColor", format!("#{:08x}", c.0))
    }
    pub fn border(self, n: Pixels) -> Self {
        self.style("borderWidth", n.0)
    }
    pub fn border_dashed(self) -> Self {
        self.style("classes", json!(["border-dashed"]))
    }
    pub fn rounded(self, n: Pixels) -> Self {
        self.style("cornerRadius", n.0)
    }
    pub fn shadow_lg(self) -> Self {
        self.style("shadowRadius", 15)
            .style("shadowOffsetY", 10)
            .style("shadowColor", "#0000001a")
    }
    presets! {
        gap_1 => gap(px(4.)), gap_2 => gap(px(8.)), gap_3 => gap(px(12.)), gap_4 => gap(px(16.)), gap_6 => gap(px(24.)),
        p_1 => p(px(4.)), p_2 => p(px(8.)), p_3 => p(px(12.)), p_4 => p(px(16.)), p_6 => p(px(24.)), p_8 => p(px(32.)),
        px_2 => px(px(8.)), px_4 => px(px(16.)), py_1 => py(px(4.)), py_2 => py(px(8.)),
        w_full => w(px(-1.)), h_full => h(px(-1.)), size_full => size(px(-1.)),
        size_4 => size(px(16.)), size_6 => size(px(24.)), size_8 => size(px(32.)), size_10 => size(px(40.)),
        text_xs => text_size(px(12.)), text_sm => text_size(px(14.)), text_base => text_size(px(16.)),
        text_lg => text_size(px(18.)), text_xl => text_size(px(20.)), text_2xl => text_size(px(24.)),
        border_1 => border(px(1.)), border_2 => border(px(2.)), rounded_sm => rounded(px(2.)),
        rounded_md => rounded(px(6.)), rounded_lg => rounded(px(8.)), rounded_xl => rounded(px(12.)),
    }
}
