//! The window on macOS: AppKit, Metal and the events a window receives.
//!
//! The window is made with AppKit, and the screen is drawn by Metal into the
//! window's Core Animation layer. No window library sits between Inuit and the
//! system: the calls here are the ones a program written against AppKit and
//! Metal makes.
//!
//! The window knows nothing about how a screen is made. When something
//! changed, such as a resize or a click, it asks the program that opened it
//! for the drawing records of the next frame and gives them to Metal.
//!
//! Typing goes through the system's own text input. The view of a window is a
//! text input client of AppKit, so a keyboard that composes text from several
//! strokes, as the Chinese and Japanese input methods do, shows what it is
//! composing in the field until the text is confirmed. The view keeps no text
//! of its own: it hands whatever the system gives it to the program as an
//! [`Input`], and the program keeps the state of the field.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::StackBlock;
use objc2::rc::Retained;
use inuit_core::edit::Move;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, DefinedClass, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSPasteboard,
    NSPasteboardTypeString, NSTextInputClient, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSPoint, NSRange, NSRect, NSRunLoop,
    NSRunLoopCommonModes, NSSize, NSString, NSTimer,
};
use objc2_metal::{MTLCommandBuffer, MTLPixelFormat};
use objc2_quartz_core::{CAMetalDrawable, CAMetalLayer};

use crate::{Input, Key};

/// The key code of Escape on every keyboard Apple lists.
const ESCAPE: u16 = 53;

/// How often an open window looks for a reason to draw, in seconds.
const TICK: f64 = 1.0 / 60.0;

/// What a program does when its window needs a frame.
pub trait Frames {
    /// Gives the drawing records of the screen at a size to `draw`.
    ///
    /// `width` and `height` are in points, and `scale` is device pixels per
    /// point. `input` is what a person did since the last frame, in the order
    /// it happened: a click, typed text, a key. A click is in device pixels of
    /// this frame. The records are valid only until `draw` returns.
    fn frame(&mut self, width: f32, height: f32, scale: f32, input: &[Input], draw: &mut dyn FnMut(inuit_gpu::Source<'_>)) -> Result<(), String>;

    /// Where the caret of the field that has the focus is, as a rectangle in
    /// device pixels from the top left of the screen at the size of the last
    /// frame. An input method shows its candidates beside it. `None` when the
    /// screen has no caret to show.
    fn caret_rect(&self) -> Option<(f32, f32, f32, f32)> {
        None
    }
}

/// What the view shares with the window.
#[derive(Default)]
pub struct Shared {
    /// What came in through the view since the last frame.
    input: Vec<Input>,
    /// Where the caret was at the last frame, in the coordinates of the
    /// screen as AppKit measures them: from the bottom left, with y going up.
    caret: Option<NSRect>,
}

// The view that fills a window. It draws nothing itself, as its layer is the
// one Metal draws into, and it takes the keyboard: it is the text input client
// of AppKit, so the system's own text input works in it.
//
// The view keeps no text. Whatever the system hands it goes into the shared
// list, and the program that keeps the state of the fields decides what it
// means.
define_class!(
    #[unsafe(super = NSView)]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<RefCell<Shared>>]
    pub struct InputView;

    impl InputView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.key(event);
        }
    }

    // SAFETY: `NSTextInputClient` has no safety requirements beyond those of
    // the methods, each of which checks what it is given.
    unsafe impl NSTextInputClient for InputView {
        #[unsafe(method(insertText:replacementRange:))]
        unsafe fn insert_text(&self, string: &AnyObject, _replacement: NSRange) {
            // The text replaces the selection of the field, which the program
            // keeps, so the replacement range the system names is not needed.
            if let Some(text) = text_of(string) {
                self.push(Input::Text(text));
            }
        }

        #[unsafe(method(doCommandBySelector:))]
        unsafe fn do_command(&self, selector: Sel) {
            if let Some(key) = key_of(selector) {
                self.push(Input::Key(key));
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        unsafe fn set_marked(&self, string: &AnyObject, selected: NSRange, _replacement: NSRange) {
            if let Some(text) = text_of(string) {
                let end = selected.location.saturating_add(selected.length);
                self.push(Input::Marked { text, selected: selected.location..end });
            }
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.push(Input::Unmarked);
        }

        // The program keeps the text of the field, so the view answers the
        // questions of an input method about it with nothing.
        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            NSRange::new(0, 0)
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            NSRange::new(usize::MAX, 0)
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            false
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        unsafe fn attributed_substring(&self, _range: NSRange, _actual: objc2_foundation::NSRangePointer) -> Option<Retained<NSAttributedString>> {
            None
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::from_slice(&[])
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        unsafe fn first_rect(&self, _range: NSRange, _actual: objc2_foundation::NSRangePointer) -> NSRect {
            // The candidates of an input method appear beside the caret. Where
            // the program has said nothing, they appear over the view itself.
            self.ivars().borrow().caret.unwrap_or_else(|| {
                let bounds = self.bounds();
                self.convertRect_toView(bounds, None)
            })
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> usize {
            0
        }
    }
);

impl InputView {
    /// Puts one thing a person did on the list the next frame is given.
    fn push(&self, input: Input) {
        self.ivars().borrow_mut().input.push(input);
    }

    /// Takes a key event as the first responder does.
    ///
    /// Command-A and Command-V are read here, because a window without menus
    /// gives them to nobody: AppKit finds them in the Edit menu, which this
    /// window has not. Every other key goes through the system's text input,
    /// which hands back text, a command, or the composition of an input method.
    fn key(&self, event: &NSEvent) {
        if event.modifierFlags().contains(NSEventModifierFlags::Command) {
            let letters = event.charactersIgnoringModifiers().map(|text| text.to_string()).unwrap_or_default();
            match letters.as_str() {
                "a" => {
                    self.push(Input::Key(Key::SelectAll));
                    return;
                }
                "v" => {
                    let text = unsafe {
                        // SAFETY: the type is a static string AppKit defines.
                        NSPasteboard::generalPasteboard().stringForType(NSPasteboardTypeString)
                    };
                    if let Some(text) = text {
                        self.push(Input::Pasted(text.to_string()));
                    }
                    return;
                }
                _ => {}
            }
        }
        let events = NSArray::from_slice(&[event]);
        self.interpretKeyEvents(&events);
    }
}

/// The text of what the system's text input hands over: a string or an
/// attributed string.
fn text_of(string: &AnyObject) -> Option<String> {
    if let Some(text) = string.downcast_ref::<NSString>() {
        return Some(text.to_string());
    }
    string.downcast_ref::<NSAttributedString>().map(|text| text.string().to_string())
}

/// The key a command of the system names, when it is one Inuit knows. The
/// commands come from the key bindings of the system, so they are the same on
/// every keyboard layout.
fn key_of(selector: Sel) -> Option<Key> {
    let (to, extend) = match selector.name().to_bytes() {
        b"moveLeft:" => (Move::Backward, false),
        b"moveLeftAndModifySelection:" => (Move::Backward, true),
        b"moveRight:" => (Move::Forward, false),
        b"moveRightAndModifySelection:" => (Move::Forward, true),
        b"moveToLeftEndOfLine:" | b"moveToBeginningOfDocument:" | b"moveUp:" => (Move::Start, false),
        b"moveToLeftEndOfLineAndModifySelection:" | b"moveToBeginningOfDocumentAndModifySelection:" | b"moveUpAndModifySelection:" => {
            (Move::Start, true)
        }
        b"moveToRightEndOfLine:" | b"moveToEndOfDocument:" | b"moveDown:" => (Move::End, false),
        b"moveToRightEndOfLineAndModifySelection:" | b"moveToEndOfDocumentAndModifySelection:" | b"moveDownAndModifySelection:" => {
            (Move::End, true)
        }
        b"deleteBackward:" => return Some(Key::Backspace),
        b"deleteForward:" => return Some(Key::Delete),
        b"selectAll:" => return Some(Key::SelectAll),
        _ => return None,
    };
    Some(Key::Move { to, extend })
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
    view: Retained<InputView>,
    layer: Retained<CAMetalLayer>,
    renderer: inuit_gpu::Renderer,
    frames: Box<dyn Frames>,
    /// The size of the content in points and the scale of its screen, as
    /// they were at the last frame.
    size: (f32, f32, f32),
    /// Whether the screen has to be drawn again.
    dirty: bool,
    /// What came in through the view since the last frame: typed text, keys
    /// and the compositions of an input method.
    shared: Rc<RefCell<Shared>>,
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
        let shared = Rc::new(RefCell::new(Shared::default()));
        let allocated = InputView::alloc(main).set_ivars(Rc::clone(&shared));
        // SAFETY: the rectangle is finite, this is the main thread, and the
        // signature is that of NSView's initializer.
        let view: Retained<InputView> = unsafe { msg_send![super(allocated), initWithFrame: content] };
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
                shared,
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
        // The view takes the keyboard: it is the first responder, so AppKit
        // sends it every key, and the system's text input works through it.
        app.window.makeFirstResponder(Some(&*app.view));
        drop(app);

        // Clicks reach the program through a monitor, which sees every event
        // the program receives before it is sent on. A key is left to AppKit,
        // which sends it to the view as first responder; Escape is taken here,
        // as it closes the window.
        let events = state.clone();
        let monitor = StackBlock::new(move |event: NonNull<NSEvent>| -> *mut NSEvent {
            let event = unsafe { event.as_ref() };
            handle(&events, event, false);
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

    /// Gives an event to the window as a running window receives it: a mouse
    /// click is taken as a tap on the screen, and a key reaches the view that
    /// is the first responder, where the system's text input reads it.
    pub fn handle(&self, event: &NSEvent) {
        handle(&self.state, event, true);
    }

    /// The view that takes the keyboard, which the system's text input sends
    /// its text to as the methods of `NSTextInputClient`. A test can send it
    /// what an input method sends.
    pub fn text_input(&self) -> Retained<InputView> {
        Retained::clone(&self.state.borrow().view)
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
///
/// The monitor of a running window passes a key on to AppKit, which sends it to
/// the first responder. A test has no AppKit to do that, so it asks for the key
/// to be given to the view here.
fn handle(state: &Rc<RefCell<App>>, event: &NSEvent, to_view: bool) {
    let mut guard = state.borrow_mut();
    let app = &mut *guard;
    match event.r#type() {
        NSEventType::LeftMouseDown => app.click(event.locationInWindow()),
        NSEventType::KeyDown if event.keyCode() == ESCAPE => app.ns_app.terminate(None),
        NSEventType::KeyDown if to_view => app.key(event),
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
        // A click on the screen gives the view the keyboard, as a click on a
        // control does.
        self.window.makeFirstResponder(Some(&*self.view));
    }

    /// Hands a key to the view as the first responder gets it.
    fn key(&mut self, event: &NSEvent) {
        self.window.makeFirstResponder(Some(&*self.view));
        self.view.keyDown(event);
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
    // A click or a key is answered on a screen that was just made.
    let tap = app.tap.take();
    let mut input = std::mem::take(&mut app.shared.borrow_mut().input);
    if let Some((x, y)) = tap {
        input.push(Input::Tap(x, y));
    }
    if !app.dirty && input.is_empty() {
        return false;
    }
    app.dirty = false;
    let Some(drawable) = app.layer.nextDrawable() else {
        // Every drawable is still on the screen. The next tick draws.
        app.dirty = true;
        app.shared.borrow_mut().input = input;
        return false;
    };
    let mut failure = None;
    let mut commands = None;
    let drawn = app.frames.frame(width, height, scale, &input, &mut |source| {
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
    // The caret is told to the view in the coordinates of the screen, where
    // an input method places its candidates.
    app.shared.borrow_mut().caret = app.frames.caret_rect().map(|(x, y, w, h)| {
        let rect = NSRect { origin: NSPoint { x: (x / scale) as f64, y: (height - (y + h) / scale) as f64 }, size: NSSize { width: (w / scale) as f64, height: (h / scale) as f64 } };
        app.window.convertRectToScreen(app.view.convertRect_toView(rect, None))
    });
    true
}
