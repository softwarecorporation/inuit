//! Shows an Inuit screen in a window on macOS.
//!
//! The window is made with AppKit, and the screen is drawn by Metal into the
//! window's Core Animation layer. No window library sits between Inuit and the
//! system: the calls here are the ones a program written against AppKit and
//! Metal makes.
//!
//! The window knows nothing about how a screen is made. When something
//! changed, such as a resize or a click, it asks the program that opened it
//! for the drawing records of the next frame and gives them to Metal.

#![cfg(target_os = "macos")]
#![forbid(unsafe_op_in_unsafe_fn)]

use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::StackBlock;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::MainThreadOnly;
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent, NSEventMask, NSEventType, NSView, NSWindow,
    NSWindowStyleMask,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer};
use objc2_metal::{MTLCommandBuffer, MTLPixelFormat};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

/// The key code of Escape on every keyboard Apple lists.
const ESCAPE: u16 = 53;

/// How often an open window looks for a reason to draw, in seconds.
const TICK: f64 = 1.0 / 60.0;

/// What a program does when its window needs a frame.
pub trait Frames {
    /// Gives the drawing records of the screen at a size to `draw`.
    ///
    /// `width` and `height` are in points, and `scale` is device pixels per
    /// point. `tap` is a click that came in since the last frame, in device
    /// pixels of this frame, if one did. The records are valid only until
    /// `draw` returns.
    fn frame(&mut self, width: f32, height: f32, scale: f32, tap: Option<(f32, f32)>, draw: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String>;
}

/// How a window opens.
pub struct Options {
    /// The size of the window's content, in points.
    pub size: (f32, f32),
    /// The text in the title bar.
    pub title: String,
}

/// What the window keeps to draw the next frame.
struct App {
    ns_app: Retained<NSApplication>,
    window: Retained<NSWindow>,
    /// The view that fills the window. Its layer is the one Metal draws into.
    view: Retained<NSView>,
    layer: Retained<CAMetalLayer>,
    renderer: inuit_gpu::Renderer,
    frames: Box<dyn Frames>,
    /// The size of the content in points and the scale of its screen, as
    /// they were at the last frame.
    size: (f32, f32, f32),
    /// Whether the screen has to be drawn again.
    dirty: bool,
    /// A click that came in since the last frame, in device pixels.
    tap: Option<(f32, f32)>,
    /// The commands of the last frame, which may still be running.
    last: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
}

/// An open window that shows a screen.
pub struct Window {
    state: Rc<RefCell<App>>,
}

impl Window {
    /// Opens a window. It must be done on the main thread.
    ///
    /// The window keeps the `frames` object until it is closed.
    pub fn open(options: Options, frames: Box<dyn Frames>) -> Result<Self, String> {
        let main = MainThreadMarker::new().ok_or("a window can be opened only on the main thread")?;
        let ns_app = NSApplication::sharedApplication(main);
        ns_app.setActivationPolicy(NSApplicationActivationPolicy::Regular);
        let renderer = inuit_gpu::Renderer::new()?;
        let (width, height) = options.size;
        let content = NSRect { origin: NSPoint { x: 0.0, y: 0.0 }, size: NSSize { width: width as f64, height: height as f64 } };
        // SAFETY: the rectangle is finite and this is the main thread.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(main),
                content,
                NSWindowStyleMask::Titled | NSWindowStyleMask::Closable | NSWindowStyleMask::Resizable | NSWindowStyleMask::Miniaturizable,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.setTitle(&NSString::from_str(&options.title));
        window.center();
        // The layer Metal draws into. Its pixels are blue, green, red and an
        // unused byte, the same as a picture of the processor's painter.
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(renderer.device()));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        let view = NSView::initWithFrame(NSView::alloc(main), content);
        view.setWantsLayer(true);
        view.setLayer(Some(&layer));
        window.setContentView(Some(&view));
        Ok(Self {
            state: Rc::new(RefCell::new(App {
                ns_app: Retained::clone(&ns_app),
                window,
                view,
                layer,
                renderer,
                frames,
                size: (0.0, 0.0, 0.0),
                dirty: true,
                tap: None,
                last: None,
            })),
        })
    }

    /// Shows the window on the screen until it is closed, with its close
    /// button or with Escape. This does not return until then.
    pub fn run(self) -> Result<(), String> {
        let state = self.state.clone();
        let app = state.borrow();
        let ns_app = Retained::clone(&app.ns_app);
        let number = app.window.windowNumber();
        app.window.makeKeyAndOrderFront(None);
        drop(app);

        // Clicks and key presses reach the program through a monitor, which
        // sees every event the program receives before it is sent on.
        let events = state.clone();
        let monitor = StackBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            let event = unsafe { event.as_ref() };
            handle(&events, event);
            event as *const NSEvent as *mut NSEvent
        });
        let _monitor = unsafe {
            NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::LeftMouseDown | NSEventMask::KeyDown, &monitor)
        };
        // The timer runs while the window is being resized too.
        let ticks = state.clone();
        let timer_block = StackBlock::new(move |_timer: NonNull<NSTimer>| {
            let closing = !ticks.borrow().window.isVisible();
            if closing {
                ticks.borrow().ns_app.terminate(None);
            } else {
                draw(&ticks);
            }
        });
        // SAFETY: the block is alive for the call, and the timer keeps its own copy.
        let timer = unsafe { NSTimer::timerWithTimeInterval_repeats_block(TICK, true, &timer_block) };
        // SAFETY: the timer and the mode are alive for the call.
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, &NSRunLoopCommonModes) };

        ns_app.finishLaunching();
        ns_app.activate();
        eprintln!("inuit: window {number}");
        ns_app.run();
        drop((timer, timer_block, _monitor, monitor));
        Ok(())
    }

    /// Changes the size of the window's content, in points. The screen is
    /// laid out again at the new size by the next draw.
    pub fn resize(&self, size: (f32, f32)) {
        self.state.borrow().window.setContentSize(NSSize { width: size.0 as f64, height: size.1 as f64 });
    }

    /// The device pixels of the window for each point of its content.
    pub fn scale(&self) -> f32 {
        self.state.borrow().window.backingScaleFactor() as f32
    }

    /// Gives an event to the window, as the monitor of a running window does.
    /// A mouse click is taken as a tap on the screen.
    pub fn handle(&self, event: &NSEvent) {
        handle(&self.state, event);
    }

    /// Draws the screen if something changed since the last draw, and says
    /// whether it did.
    pub fn draw(&self) -> bool {
        draw(&self.state)
    }
}

/// Opens a window that shows a screen, and does not return until the window
/// is closed. It must be called on the main thread.
pub fn show(options: Options, frames: Box<dyn Frames>) -> Result<(), String> {
    Window::open(options, frames)?.run()
}

/// What an event means to the window.
fn handle(state: &Rc<RefCell<App>>, event: &NSEvent) {
    let mut guard = state.borrow_mut();
    let app = &mut *guard;
    match event.r#type() {
        NSEventType::LeftMouseDown => app.click(event.locationInWindow()),
        NSEventType::KeyDown if event.keyCode() == ESCAPE => app.ns_app.terminate(None),
        _ => {}
    }
}

impl App {
    /// Takes a click at a point of the window, whose origin is the bottom
    /// left corner of the content, with y going up.
    ///
    /// A point of the screen has its origin at the top left corner, with y
    /// going down, and it is in device pixels.
    fn click(&mut self, point: NSPoint) {
        let point = self.view.convertPoint_fromView(point, None);
        let height = self.view.bounds().size.height;
        let scale = self.window.backingScaleFactor() as f32;
        self.tap = Some((point.x as f32 * scale, ((height - point.y) as f32) * scale));
    }
}

/// Looks for a reason to draw the screen, and draws it into a drawable.
/// Returns whether it drew.
fn draw(state: &Rc<RefCell<App>>) -> bool {
    let mut guard = state.borrow_mut();
    let app = &mut *guard;
    let content = app.window.contentRectForFrameRect(app.window.frame());
    let (width, height) = (content.size.width as f32, content.size.height as f32);
    let scale = app.window.backingScaleFactor() as f32;
    let (pixels_w, pixels_h) = ((width * scale).round() as u32, (height * scale).round() as u32);
    if pixels_w == 0 || pixels_h == 0 {
        return false;
    }
    if app.size != (width, height, scale) {
        // The last frame may still be reading the size of the screen on the
        // graphics processor.
        if let Some(last) = app.last.take() {
            last.waitUntilCompleted();
        }
        app.layer.setDrawableSize(CGSize { width: pixels_w as f64, height: pixels_h as f64 });
        app.size = (width, height, scale);
        app.dirty = true;
    }
    // A click is answered on a screen that was just made.
    let tap = app.tap.take();
    if !app.dirty && tap.is_none() {
        return false;
    }
    app.dirty = false;
    let Some(drawable) = app.layer.nextDrawable() else {
        // Every drawable is still on the screen. The next tick draws.
        app.dirty = true;
        app.tap = tap;
        return false;
    };
    let mut failure = None;
    let mut commands = None;
    let drawn = app.frames.frame(width, height, scale, tap, &mut |source| {
        match app.renderer.present(&source, &drawable.texture(), drawable.as_ref(), pixels_w, pixels_h) {
            Ok(shown) => commands = Some(shown),
            Err(error) => failure = Some(error),
        }
    });
    // The commands may still be running when the next frame is made.
    app.last = commands;
    if let Some(error) = failure.or(drawn.err()) {
        eprintln!("inuit: {error}");
        app.ns_app.terminate(None);
    }
    true
}
