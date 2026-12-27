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
//! composing in the field until the text is confirmed. The view decides nothing
//! about the text: it hands whatever the system gives it to the program as an
//! [`Input`], and the program keeps the state of the field. To answer what the
//! system asks about the field, the view repeats what the program reported of
//! it at the last frame, with what the system's text input changed since.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::rc::Rc;

use block2::RcBlock;
use objc2::rc::Retained;
use inuit_core::edit::Move;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, AnyThread, DefinedClass, MainThreadOnly};
use objc2_app_kit::{NSCursor, NSTrackingArea, NSTrackingAreaOptions as Tracking};
use objc2_app_kit::{
    NSAccessibility, NSAccessibilityButtonRole, NSAccessibilityElement, NSAccessibilityStaticTextRole, NSAccessibilityTextFieldRole,
    NSAccessibilityFocusedUIElementChangedNotification, NSAccessibilityPostNotification, NSAccessibilityValueChangedNotification,
    NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSEvent, NSEventModifierFlags, NSEventType, NSPasteboard,
    NSPasteboardTypeString, NSTextInputClient, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSPoint, NSRange, NSRect, NSRunLoop,
    NSRunLoopCommonModes, NSSize, NSString, NSTimer,
};
use objc2_metal::{MTLCommandBuffer, MTLDrawable, MTLPixelFormat};
use objc2_quartz_core::{CACurrentMediaTime, CADisplayLink, CAMetalDrawable, CAMetalLayer};

use crate::{Chord, Field, Frames, Input, Key};

/// The key code of Escape on every keyboard Apple lists.
const ESCAPE: u16 = 53;

/// Where AppKit puts a range it does not have: `NSNotFound`.
const NOT_FOUND: usize = isize::MAX as usize;

/// Fallback on systems without view display links.
const TICK: f64 = 1.0 / 60.0;

/// One drawable request, in Core Animation host seconds. `target` is the
/// display link prediction or `now` for manual, late and timer-driven draws.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameTime {
    pub id: u64,
    pub now: f64,
    pub target: f64,
}

impl FrameTime {
    /// Sample the original layout and report whether to request another tick.
    /// Draw the returned layout even when the spring has just stopped.
    pub fn motion<'a>(
        self,
        screen: &inuit_core::Screen<'_>,
        base: &inuit_layout::Layout<'a>,
        store: &inuit_layout::motion::Store<'_>,
        bindings: &[inuit_layout::motion::Translation<'a>],
        scratch: &mut inuit_core::scratch::Scratch<'a>,
    ) -> Result<(inuit_layout::Layout<'a>, bool), inuit_layout::motion::MotionError> {
        use inuit_layout::motion::{MotionError, present};
        let layout = present(screen, base, store, bindings, self.target, scratch)?;
        Ok((layout, store.any_running(self.target).map_err(MotionError::Sample)?))
    }
}

/// What the view shares with the window.
#[derive(Default)]
pub struct Shared {
    app: std::rc::Weak<RefCell<App>>,
    standalone: bool,
    #[cfg(feature = "macos-escape")]
    handles_escape: bool,
    #[cfg(feature = "macos-escape")]
    held_escape: bool,
    pointing_hand: bool,
    focused: Option<Retained<NSAccessibilityElement>>,
    capture: Option<Rc<std::cell::Cell<bool>>>,
    /// What came in through the view since the last frame.
    input: Vec<Input>,
    repeats: Vec<usize>,
    #[cfg(feature = "macos-wheel-origin")]
    wheel_lines: Option<Vec<(usize, f32)>>,
    /// The caret in view points. The window can move between frames.
    caret: Option<NSRect>,
    /// What the system's text input is told about the field that has the
    /// focus: the text the program reported at the last frame, with what the
    /// system's text input changed since.
    editing: Editing,
}

/// What the system's text input is told about the field that has the focus:
/// its text in UTF-16 units, as AppKit counts positions, where its selection
/// is, and what is being composed in it.
///
/// The program reports the field with each frame. What the system's text
/// input changes is reflected at once, before the next frame, so that it is
/// never told a state that contradicts what it was just given.
#[derive(Default)]
struct Editing {
    text: Vec<u16>,
    caret: usize,
    anchor: usize,
    marked: Option<(usize, usize)>,
}

/// The range of the field's text, in UTF-16 units, that the system's text
/// input named when it named one. It names none with `NSNotFound`.
fn range_of(replacement: NSRange) -> Option<std::ops::Range<usize>> {
    (replacement.location != NOT_FOUND).then(|| replacement.location..replacement.location.saturating_add(replacement.length))
}

impl Editing {
    // Match the field's scalar_offset for UTF-16 positions inside a pair.
    fn boundary(text: &[u16], at: usize) -> usize {
        let at = at.min(text.len());
        if matches!(text.get(at), Some(0xdc00..=0xdfff)) { at - 1 } else { at }
    }

    /// The field as the program reported it, with every position kept inside
    /// the text.
    fn reported(field: Field) -> Self {
        let text: Vec<u16> = field.text.encode_utf16().collect();
        let inside = |at| Self::boundary(&text, at);
        Self {
            caret: inside(field.caret),
            anchor: inside(field.anchor),
            marked: field.marked.map(|(start, end)| (inside(start), inside(end))),
            text,
        }
    }

    /// The selection, from its start to its end.
    fn selection(&self) -> NSRange {
        NSRange::new(self.caret.min(self.anchor), self.caret.abs_diff(self.anchor))
    }

    /// The range of the text that new text goes in: the one the system names
    /// when it names one, and otherwise what is being composed, or else the
    /// selection. The system names none with `NSNotFound`.
    fn replaced(&self, replacement: NSRange) -> (usize, usize) {
        if let Some(range) = range_of(replacement) {
            return (Self::boundary(&self.text, range.start), Self::boundary(&self.text, range.end));
        }
        self.marked.unwrap_or((self.caret.min(self.anchor), self.caret.max(self.anchor)))
    }

    /// Puts text in place of a range of the text. With `selected`, the text
    /// is a composition and `selected` is the part of it that is selected;
    /// without it, nothing stays composed and the selection stands after the
    /// text.
    fn replace(&mut self, text: &str, range: (usize, usize), selected: Option<NSRange>) {
        let units: Vec<u16> = text.encode_utf16().collect();
        let length = units.len();
        let end = range.0 + length;
        self.text.splice(range.0..range.1, units);
        let (marked, caret, anchor) = match selected {
            Some(selected) => {
                let within = |at| range.0 + Self::boundary(&self.text[range.0..end], at);
                (Some((range.0, end)), within(selected.location), within(selected.location.saturating_add(selected.length)))
            }
            None => (None, end, end),
        };
        (self.marked, self.caret, self.anchor) = (marked, caret, anchor);
    }
}

// AppKit can retain an element after a redraw. Only the current frame owns
// its action, so an old element can never press a replacement row.
define_class!(
    #[unsafe(super = NSAccessibilityElement)]
    #[thread_kind = MainThreadOnly]
    #[ivars = std::rc::Weak<dyn Fn()>]
    struct InuitControl;

    impl InuitControl {
        #[unsafe(method(accessibilityPerformPress))]
        fn press(&self) -> bool {
            // SAFETY: AppKit's role constants are immutable.
            let passive = self.accessibilityRole().is_some_and(|role| unsafe {
                &*role == NSAccessibilityStaticTextRole || &*role == objc2_app_kit::NSAccessibilityImageRole
            });
            if !passive && self.isAccessibilityEnabled() && let Some(activate) = self.ivars().upgrade() {
                activate();
                true
            } else {
                false
            }
        }
    }
);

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
        #[unsafe(method(inuitDisplayTick:))]
        fn display_tick(&self, link: &CADisplayLink) {
            let app = self.ivars().borrow().app.upgrade();
            if let Some(app) = app {
                draw(&app, link.targetTimestamp());
            }
        }

        #[unsafe(method_id(accessibilityFocusedUIElement))]
        fn focused_element(&self) -> Option<Retained<NSAccessibilityElement>> {
            self.ivars().borrow().focused.clone()
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            if let Some(window) = self.window() {
                window.makeFirstResponder(Some(self));
            }
            let (x, y) = self.point(event);
            self.push(Input::PressDown(x, y));
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let (x, y) = self.point(event);
            self.push(Input::PressUp(x, y));
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let (x, y) = self.point(event);
            self.push(Input::Drag(x, y));
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.push(Input::Hover(Some(self.point(event))));
        }

        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.push(Input::Hover(Some(self.point(event))));
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.set_pointing_hand(false);
            self.push(Input::Hover(None));
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let (x, y) = self.point(event);
            // A trackpad reports points; a conventional wheel reports lines.
            let precise = event.hasPreciseScrollingDeltas();
            let unit = if precise { 1.0 } else { 16.0 };
            let dx = -event.scrollingDeltaX() as f32;
            let dy = -event.scrollingDeltaY() as f32;
            let mut shared = self.ivars().borrow_mut();
            #[cfg(feature = "macos-wheel-origin")]
            if !precise {
                let index = shared.input.len();
                if let Some(lines) = &mut shared.wheel_lines {
                    lines.push((index, dy));
                }
            }
            shared.input.push(Input::Scroll { x, y, dx: dx * unit, dy: dy * unit });
        }

        /// The release of a key is taken here and passed to no view above this
        /// one, so that the program that holds the panel does not act on a key
        /// that was pressed in Inuit's view.
        #[unsafe(method(keyUp:))]
        fn key_up(&self, _event: &NSEvent) {}

        /// Command with another key is a key equivalent. When the system
        /// offers one to this view, the view takes it.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> objc2::runtime::Bool {
            objc2::runtime::Bool::new(self.takes_key_equivalent(event))
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            trace(event);
            self.key(event);
        }

        /// The system reports a modifier key pressed or released on its own
        /// as a change of flags.
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            trace(event);
            self.modifier(event);
        }
    }

    // SAFETY: `NSTextInputClient` has no safety requirements beyond those of
    // the methods, each of which checks what it is given.
    unsafe impl NSTextInputClient for InputView {
        #[unsafe(method(insertText:replacementRange:))]
        unsafe fn insert_text(&self, string: &AnyObject, replacement: NSRange) {
            if let Some(text) = text_of(string) {
                // The system's text input hands over a control character for
                // a key that is not text where the key bindings of the program
                // turn no command on it, as an arrow key in a panel of another
                // program. Such a character is never text.
                let text: String = text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\r' | '\t')).collect();
                if !text.is_empty() {
                    self.commit_text(text, replacement);
                }
            }
        }

        #[unsafe(method(doCommandBySelector:))]
        unsafe fn do_command(&self, selector: Sel) {
            if let Some(key) = key_of(selector) {
                self.push(Input::Key(key));
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        unsafe fn set_marked(&self, string: &AnyObject, selected: NSRange, replacement: NSRange) {
            if let Some(text) = text_of(string) {
                // A second clear after the mark is gone must not delete a new selection.
                if text.is_empty() {
                    if replacement.location != NOT_FOUND || self.hasMarkedText() {
                        self.commit_text(text, replacement);
                    }
                    return;
                }
                let mut shared = self.ivars().borrow_mut();
                let range = shared.editing.replaced(replacement);
                shared.editing.replace(&text, range, Some(selected));
                drop(shared);
                // A range the system names goes to the program as well: the
                // selection moves there and the composition takes its place.
                if let Some(range) = range_of(replacement) {
                    self.push(Input::Select { caret: range.end, anchor: range.start });
                }
                let end = selected.location.saturating_add(selected.length);
                self.push(Input::Marked { text, selected: selected.location..end });
            }
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.ivars().borrow_mut().editing.marked = None;
            self.push(Input::Unmarked);
        }

        // The program keeps the text of the field and reports it with each
        // frame. An input method is told that, and what it changed since.
        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            self.ivars().borrow().editing.selection()
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            let editing = &self.ivars().borrow().editing;
            editing.marked.map(|(start, end)| NSRange::new(start, end - start)).unwrap_or(NSRange::new(NOT_FOUND, 0))
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.ivars().borrow().editing.marked.is_some()
        }

        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        unsafe fn attributed_substring(&self, range: NSRange, actual: objc2_foundation::NSRangePointer) -> Option<Retained<NSAttributedString>> {
            let editing = &self.ivars().borrow().editing;
            // The system asks with NSNotFound when it has no range to propose.
            let mut end = range.location.saturating_add(range.length).min(editing.text.len());
            let mut start = range.location.min(end);
            if start < end {
                start = Editing::boundary(&editing.text, start);
                if Editing::boundary(&editing.text, end) < end { end += 1; }
            }
            if range.location != NOT_FOUND && !actual.is_null() {
                // SAFETY: AppKit passes room for a range, or no pointer.
                unsafe { *actual = NSRange::new(start, end - start) };
            }
            (start < end).then(|| NSAttributedString::from_nsstring(&NSString::from_str(&String::from_utf16_lossy(&editing.text[start..end]))))
        }

        #[unsafe(method_id(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::from_slice(&[])
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        unsafe fn first_rect(&self, _range: NSRange, actual: objc2_foundation::NSRangePointer) -> NSRect {
            // The candidates of an input method appear beside the caret. Where
            // the program has said nothing, they appear over the view itself.
            let shared = self.ivars().borrow();
            if !actual.is_null() {
                let at = if shared.caret.is_some() { shared.editing.caret } else { NOT_FOUND };
                // SAFETY: AppKit passes room for one range or a null pointer.
                unsafe { *actual = NSRange::new(at, 0) };
            }
            let caret = shared.caret;
            drop(shared);
            let rect = self.convertRect_toView(caret.unwrap_or_else(|| self.bounds()), None);
            self.window().map_or(rect, |window| window.convertRectToScreen(rect))
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index_for_point(&self, _point: NSPoint) -> usize {
            0
        }
    }
);

fn describe_control(element: &NSAccessibilityElement, control: &crate::Control) {
    use inuit_core::tree::Role;
    use objc2_app_kit as ax;
    use objc2_foundation::NSNumber;

    let info = &control.semantics;
    let number = |text: &str| text.parse::<f64>().ok().filter(|n| n.is_finite()).map(NSNumber::new_f64);
    // SAFETY: AppKit's role constants are immutable. Range limits and
    // numeric values are NSNumbers; editable text stays an NSString.
    unsafe {
        let role = match info.role.as_str() {
            "button" => NSAccessibilityButtonRole,
            "link" => ax::NSAccessibilityLinkRole,
            "checkbox" | "switch" => ax::NSAccessibilityCheckBoxRole,
            "radio" => ax::NSAccessibilityRadioButtonRole,
            "slider" => ax::NSAccessibilitySliderRole,
            "spinbutton" => ax::NSAccessibilityIncrementorRole,
            "progressbar" => ax::NSAccessibilityProgressIndicatorRole,
            "meter" => ax::NSAccessibilityLevelIndicatorRole,
            "textbox" | "searchbox" => NSAccessibilityTextFieldRole,
            "combobox" => ax::NSAccessibilityComboBoxRole,
            "img" | "image" => ax::NSAccessibilityImageRole,
            "group" | "form" => ax::NSAccessibilityGroupRole,
            "list" | "listbox" => ax::NSAccessibilityListRole,
            "listitem" | "option" => ax::NSAccessibilityRowRole,
            other => {
                if !other.is_empty() {
                    element.setAccessibilityRoleDescription(Some(&NSString::from_str(other)));
                }
                match control.role {
                    Role::Input if info.input_type == "range" => ax::NSAccessibilitySliderRole,
                    Role::Input => NSAccessibilityTextFieldRole,
                    Role::Text => NSAccessibilityStaticTextRole,
                    Role::Image => ax::NSAccessibilityImageRole,
                    Role::Button => NSAccessibilityButtonRole,
                    Role::List => ax::NSAccessibilityListRole,
                    Role::ListItem => ax::NSAccessibilityRowRole,
                    Role::Group | Role::Screen => ax::NSAccessibilityGroupRole,
                }
            }
        };
        element.setAccessibilityRole(Some(role));
        if info.input_type == "password" {
            element.setAccessibilitySubrole(Some(ax::NSAccessibilitySecureTextFieldSubrole));
        } else if info.role == "searchbox" || info.input_type == "search" {
            element.setAccessibilitySubrole(Some(ax::NSAccessibilitySearchFieldSubrole));
        } else if info.role == "switch" {
            element.setAccessibilitySubrole(Some(ax::NSAccessibilitySwitchSubrole));
        }
        if let Some(min) = number(&info.min) {
            element.setAccessibilityMinValue(Some(&min));
        }
        if let Some(max) = number(&info.max) {
            element.setAccessibilityMaxValue(Some(&max));
        }
        // A missing or empty live input must never reveal its template value.
        let value = control.value.as_deref().or_else(|| {
            (control.role != Role::Input && !info.value.is_empty()).then_some(info.value.as_str())
        });
        if matches!(info.role.as_str(), "checkbox" | "switch" | "radio") {
            element.setAccessibilityValue(Some(&NSNumber::new_bool(control.pressed)));
        } else if let Some(value) = value {
            if (matches!(info.role.as_str(), "spinbutton" | "progressbar" | "meter") || role == ax::NSAccessibilitySliderRole)
                && let Some(value) = number(value)
            {
                element.setAccessibilityValue(Some(&value));
            } else {
                element.setAccessibilityValue(Some(&NSString::from_str(value)));
            }
        }
    }
    element.setAccessibilityRequired(info.required);
    // AppKit has no public invalid or step property. Keep both in help
    // rather than changing the label or replacing the live value.
    let mut help = Vec::new();
    if info.invalid {
        help.push("Invalid value".to_owned());
    }
    if !info.step.is_empty() {
        help.push(format!("Step {}", info.step));
    }
    if !help.is_empty() {
        element.setAccessibilityHelp(Some(&NSString::from_str(&help.join(". "))));
    }
}

impl InputView {
    fn publish_controls(&self, controls: &[crate::Control]) {
        let mut children = Vec::with_capacity(controls.len());
        let mut focused = None;
        let height = self.bounds().size.height;
        for control in controls {
            let allocated = InuitControl::alloc(self.mtm()).set_ivars(Rc::downgrade(&control.activate));
            // SAFETY: NSAccessibilityElement uses NSObject's plain initializer.
            let element: Retained<InuitControl> = unsafe { msg_send![super(allocated), init] };
            let element = element.into_super();
            // SAFETY: the parent is a live NSView.
            unsafe { element.setAccessibilityParent(Some(self)) };
            describe_control(&element, control);
            element.setAccessibilityElement(true);
            element.setAccessibilityLabel(Some(&NSString::from_str(&control.name)));
            element.setAccessibilityIdentifier(Some(&NSString::from_str(&control.path)));
            element.setAccessibilityEnabled(!control.disabled);
            element.setAccessibilityFocused(control.focused);
            let [x, y, w, h] = control.rect.map(f64::from);
            element.setAccessibilityFrameInParentSpace(NSRect::new(NSPoint::new(x, height - y - h), NSSize::new(w, h)));
            if control.focused {
                focused = Some(element.clone());
            }
            children.push(element);
        }
        // Resolve both directions within this frame, regardless of draw order.
        // AppKit holds the title weakly and the elements it titles strongly.
        for (control, element) in controls.iter().zip(&children) {
            let lookup = |path: &str| {
                if path.is_empty() || path == control.path {
                    return None;
                }
                controls.iter().position(|c| c.path == path).map(|i| &children[i])
            };
            // SAFETY: each linked object is an NSAccessibilityElement of this view.
            unsafe {
                if let Some(label) = lookup(&control.semantics.labelled_by) {
                    element.setAccessibilityTitleUIElement(Some(label));
                }
                if let Some(target) = lookup(&control.semantics.label_for) {
                    let targets = NSArray::<AnyObject>::from_slice(&[target]);
                    element.setAccessibilityServesAsTitleForUIElements(Some(&targets));
                }
            }
        }
        let previous = self.ivars().borrow_mut().focused.take();
        let changed = previous.as_ref().and_then(|c| c.accessibilityIdentifier())
            != focused.as_ref().and_then(|c| c.accessibilityIdentifier());
        self.ivars().borrow_mut().focused = focused.clone();
        let children: Vec<&AnyObject> = children.iter().map(|c| -> &AnyObject { c }).collect();
        // SAFETY: every child is an NSAccessibilityElement of this view.
        unsafe {
            self.setAccessibilityChildren(Some(&NSArray::from_slice(&children)));
            if let Some(element) = focused {
                if changed {
                    NSAccessibilityPostNotification(&element, NSAccessibilityFocusedUIElementChangedNotification);
                } else if let Some(old) = previous.and_then(|c| c.accessibilityValue())
                    && let Some(new) = element.accessibilityValue() {
                    let equal: bool = msg_send![&*old, isEqual: &*new];
                    if !equal { NSAccessibilityPostNotification(&element, NSAccessibilityValueChangedNotification); }
                }
            }
        }
    }

    fn set_pointing_hand(&self, hand: bool) {
        // The cursor belongs to the application. An idle panel must not
        // replace the cursor set by another view when it redraws.
        if hand {
            NSCursor::pointingHandCursor().set();
        } else if self.ivars().borrow().pointing_hand {
            NSCursor::arrowCursor().set();
        }
        self.ivars().borrow_mut().pointing_hand = hand;
    }

    fn point(&self, event: &NSEvent) -> (f32, f32) {
        let point = self.convertPoint_fromView(event.locationInWindow(), None);
        let scale = self.window().map_or(1.0, |w| w.backingScaleFactor());
        ((point.x * scale) as f32, ((self.bounds().size.height - point.y) * scale) as f32)
    }

    fn commit_text(&self, text: String, replacement: NSRange) {
        let mut shared = self.ivars().borrow_mut();
        let range = shared.editing.replaced(replacement);
        shared.editing.replace(&text, range, None);
        shared.input.push(match range_of(replacement) {
            Some(range) => Input::Replace { range, text },
            None => Input::Text(text),
        });
    }

    /// Puts one thing a person did on the list the next frame is given.
    fn push(&self, input: Input) {
        self.ivars().borrow_mut().input.push(input);
    }

    /// Whether Inuit takes a key held with Command, and does what it names.
    fn takes_key_equivalent(&self, event: &NSEvent) -> bool {
        if event.modifierFlags().contains(NSEventModifierFlags::Command) {
            self.key(event);
            return true;
        }
        false
    }

    /// Takes a key event as the first responder does.
    ///
    /// Command with another key is read here, because a window without menus
    /// gives it to nobody. A key that gives no text of its own is read from
    /// its place on the keyboard, so that it does not depend on the key
    /// bindings of the program Inuit is embedded in: there an arrow key can
    /// come back from the system's text input as a control character.
    fn key(&self, event: &NSEvent) {
        if event.r#type() != NSEventType::KeyDown {
            return;
        }
        if event.isARepeat() {
            // AppKit may synchronously commit text or produce several inputs.
            let start = self.ivars().borrow().input.len();
            self.dispatch_key(event);
            let mut shared = self.ivars().borrow_mut();
            let end = shared.input.len();
            shared.repeats.extend(start..end);
        } else {
            // A fresh Escape starts a new sequence even if capture or a
            // modifier takes the first key down.
            #[cfg(feature = "macos-escape")]
            if event.keyCode() == ESCAPE {
                self.ivars().borrow_mut().held_escape = false;
            }
            self.dispatch_key(event);
        }
    }

    fn escape_quits(&self, event: &NSEvent) -> bool {
        if event.keyCode() != ESCAPE || modified(event) || !self.ivars().borrow().standalone {
            return false;
        }
        #[cfg(feature = "macos-escape")]
        if !event.modifierFlags().intersects(NSEventModifierFlags::Shift | NSEventModifierFlags::Function) {
            // A handler can remove itself on the first press. Holding that
            // same key must not turn its next repeat into a quit.
            let mut shared = self.ivars().borrow_mut();
            shared.held_escape |= shared.handles_escape;
            return !shared.held_escape;
        }
        true
    }

    fn dispatch_key(&self, event: &NSEvent) {
        // Modifiers normally arrive as flagsChanged, but a host can also
        // forward a key down for one of their physical keys.
        if modifier_of(event.keyCode()).is_some() {
            self.modifier(event);
            return;
        }
        if self.ivars().borrow().capture.as_ref().is_some_and(|flag| flag.replace(false)) {
            self.push(Input::Key(Key::Command(chord(event))));
            return;
        }
        if self.escape_quits(event) {
            NSApplication::sharedApplication(self.mtm()).terminate(None);
            return;
        }
        let flags = event.modifierFlags();
        if modified(event) {
            let shortcut = chord(event);
            self.push(Input::Key(Key::Command(shortcut.clone())));
            match shortcut.name.as_str() {
                "cmd+a" => self.push(Input::Key(Key::SelectAll)),
                "cmd+v" => {
                    let text = unsafe {
                        // SAFETY: the type is a static string AppKit defines.
                        NSPasteboard::generalPasteboard().stringForType(NSPasteboardTypeString)
                    };
                    if let Some(text) = text {
                        self.push(Input::Pasted(text.to_string()));
                    }
                }
                _ if flags.contains(NSEventModifierFlags::Command) && matches!(event.keyCode(), 123..=126) => {
                    let to = if matches!(event.keyCode(), 123 | 126) { Move::Start } else { Move::End };
                    self.push(Input::Key(Key::Move { to, extend: flags.contains(NSEventModifierFlags::Shift) }));
                }
                // Option can produce text, including a dead key. Let AppKit
                // compose it, but never interpret a shortcut as a second Tab.
                _ if !flags.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Command)
                    && matches!(special(event.keyCode()), None | Some("space")) => self.interpret_key(event),
                _ => {}
            }
            return;
        }
        if !self.hasMarkedText() {
            if let Some(key) = plain_key(event) {
                self.push(Input::Key(key));
                return;
            }
        }
        self.interpret_key(event);
    }

    /// Reports a modifier key pressed on its own or released on its own. The
    /// event holds the flags as they are after the change, so the flag of the
    /// modifier says whether it is now held. A modifier alone is never text
    /// and does not end a capture of a key.
    fn modifier(&self, event: &NSEvent) {
        if let Some((modifier, flag)) = modifier_of(event.keyCode()) {
            self.push(Input::Key(Key::Modifier { modifier, pressed: event.modifierFlags().contains(flag) }));
        }
    }

    /// Hands a key to the system's text input, which gives back text, a
    /// command for a key that is not text, or the composition of an input
    /// method.
    fn interpret_key(&self, event: &NSEvent) {
        let events = NSArray::from_slice(&[event]);
        self.interpretKeyEvents(&events);
    }
}

/// A modifier key by its key codes, on every keyboard Apple lists, and the
/// flag that is set while the key is held. The flag of Caps Lock is set while
/// Caps Lock is on, so pressing that key again reports it released.
fn modifier_of(code: u16) -> Option<(&'static str, NSEventModifierFlags)> {
    use NSEventModifierFlags as Flags;
    Some(match code {
        59 | 62 => ("ctrl", Flags::Control),
        58 | 61 => ("alt", Flags::Option),
        56 | 60 => ("shift", Flags::Shift),
        54 | 55 => ("cmd", Flags::Command),
        57 => ("caps-lock", Flags::CapsLock),
        63 => ("fn", Flags::Function),
        _ => return None,
    })
}

/// A key that gives no text of its own, read from its place on the
/// keyboard. The places are the same on every keyboard layout, and the same
/// in a window of Inuit's own and in a panel of another program.
///
/// An arrow key is a key event for the program and never text, in a window of
/// Inuit's own as well as in a panel of another program. Left and right also
/// move the caret of the field that has the focus.
fn plain_key(event: &NSEvent) -> Option<Key> {
    let shift = event.modifierFlags().contains(NSEventModifierFlags::Shift);
    match event.keyCode() {
        123 => Some(Key::Move { to: Move::Backward, extend: shift }),
        124 => Some(Key::Move { to: Move::Forward, extend: shift }),
        125 => Some(Key::Down),
        126 => Some(Key::Up),
        53 => Some(Key::Escape),
        48 if shift => Some(Key::BackTab),
        48 => Some(Key::Tab),
        36 | 76 => Some(Key::Enter),
        51 => Some(Key::Backspace),
        117 => Some(Key::Delete),
        _ => None,
    }
}

/// Says each key and each change of the modifiers the view is given when
/// `INUIT_TRACE_KEYS` is set, so that a program that holds a panel can find
/// where a key is lost on its way to Inuit.
fn trace(event: &NSEvent) {
    if std::env::var_os("INUIT_TRACE_KEYS").is_some() {
        let kind = if event.r#type() == NSEventType::KeyDown { "down" } else { "flags changed" };
        eprintln!("inuit: key {kind}, code {}, modifiers {:#x}", event.keyCode(), event.modifierFlags().0);
    }
}

fn modified(event: &NSEvent) -> bool {
    use NSEventModifierFlags as Flags;
    event.modifierFlags().intersects(Flags::Control | Flags::Option | Flags::Command)
}

fn chord(event: &NSEvent) -> Chord {
    use NSEventModifierFlags as Flags;
    let flags = event.modifierFlags();
    let (ctrl, alt, shift, cmd) = (flags.contains(Flags::Control), flags.contains(Flags::Option), flags.contains(Flags::Shift), flags.contains(Flags::Command));
    let name = special(event.keyCode()).map(str::to_owned).unwrap_or_else(|| {
        event.charactersIgnoringModifiers().map(|s| s.to_string()).filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("key-{}", event.keyCode()))
    });
    let name = Key::chord(&name, ctrl, alt, shift, cmd);
    let physical = place(event.keyCode()).map(|place| Key::chord(place, ctrl, alt, shift, cmd));
    Chord { name, physical }
}

fn special(code: u16) -> Option<&'static str> {
    Some(match code {
        49 => "space", 48 => "tab", 36 | 76 => "enter", 53 => "escape",
        51 => "backspace", 117 => "delete", 126 => "up", 125 => "down",
        123 => "left", 124 => "right", 115 => "home", 119 => "end",
        116 => "page-up", 121 => "page-down",
        122 => "f1", 120 => "f2", 99 => "f3", 118 => "f4",
        96 => "f5", 97 => "f6", 98 => "f7", 100 => "f8",
        101 => "f9", 109 => "f10", 103 => "f11", 111 => "f12",
        _ => return None,
    })
}

/// The name of a key by its place on the keyboard: the key codes of Apple,
/// read as the layout of the United States names them. The places are the same
/// on every keyboard layout, so a program keeps this name where the character
/// a key gives changes with the layout.
///
/// A letter, a digit or a sign is the character the layout of the United
/// States gives it, whatever Shift gives: Shift and the key `7` are named
/// `shift+7`, where a German layout gives `/`. The keys of the numeric pad,
/// other than its Enter, are not named.
fn place(code: u16) -> Option<&'static str> {
    Some(match code {
        0 => "a", 1 => "s", 2 => "d", 3 => "f", 4 => "h", 5 => "g", 6 => "z", 7 => "x", 8 => "c", 9 => "v", 11 => "b",
        12 => "q", 13 => "w", 14 => "e", 15 => "r", 16 => "y", 17 => "t",
        18 => "1", 19 => "2", 20 => "3", 21 => "4", 22 => "6", 23 => "5", 24 => "=", 25 => "9", 26 => "7", 27 => "-",
        28 => "8", 29 => "0", 30 => "]", 31 => "o", 32 => "u", 33 => "[", 34 => "i", 35 => "p",
        37 => "l", 38 => "j", 39 => "'", 40 => "k", 41 => ";", 42 => "\\", 43 => ",", 44 => "/", 45 => "n", 46 => "m",
        47 => ".", 50 => "`",
        _ => return special(code),
    })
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
        b"insertNewline:" | b"insertLineBreak:" => return Some(Key::Enter),
        b"cancelOperation:" => return Some(Key::Escape),
        b"insertTab:" => return Some(Key::Tab),
        b"insertBacktab:" => return Some(Key::BackTab),
        b"moveUp:" => return Some(Key::Up),
        b"moveDown:" => return Some(Key::Down),
        b"moveToLeftEndOfLine:" | b"moveToBeginningOfDocument:" => (Move::Start, false),
        b"moveToLeftEndOfLineAndModifySelection:" | b"moveToBeginningOfDocumentAndModifySelection:" | b"moveUpAndModifySelection:" => {
            (Move::Start, true)
        }
        b"moveToRightEndOfLine:" | b"moveToEndOfDocument:" => (Move::End, false),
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
    /// The commands of the last frame, which may still be running.
    last: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    serial: u64,
    displayed: f64,
    feedback: std::sync::mpsc::Sender<(FrameTime, f64)>,
    reports: std::sync::mpsc::Receiver<(FrameTime, f64)>,
    /// Why the next presentation fails, when a test chose a reason with
    /// [`Attached::fail_next_presentation`].
    failure: Option<String>,
}

/// An open window that shows a screen.
pub struct Window {
    ns_app: Retained<NSApplication>,
    window: Retained<NSWindow>,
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
        let state = App::new(main, content, frames)?;
        state.borrow().shared.borrow_mut().standalone = true;
        state.borrow().sync_escape();
        window.setContentView(Some(&state.borrow().view));
        Ok(Self { ns_app, window, state })
    }
}

impl App {
    // Sample registration outside keyDown: AppKit can reenter while a frame
    // holds a mutable borrow of the app. Panels always receive Escape.
    fn sync_escape(&self) {
        #[cfg(feature = "macos-escape")]
        if self.shared.borrow().standalone {
            self.shared.borrow_mut().handles_escape = self.frames.handles_escape();
        }
    }

    fn new(main: MainThreadMarker, content: NSRect, mut frames: Box<dyn Frames>) -> Result<Rc<RefCell<Self>>, String> {
        let renderer = inuit_gpu::Renderer::new()?;
        // The layer Metal draws into. Its pixels are blue, green, red and an
        // unused byte, the same as a picture of the processor's painter.
        let layer = CAMetalLayer::new();
        layer.setDevice(Some(renderer.device()));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        let shared = Rc::new(RefCell::new(Shared {
            capture: frames.key_capture(),
            #[cfg(feature = "macos-wheel-origin")]
            wheel_lines: frames.macos_wheel_metadata().then(Vec::new),
            ..Shared::default()
        }));
        let allocated = InputView::alloc(main).set_ivars(Rc::clone(&shared));
        // SAFETY: the rectangle is finite, this is the main thread, and the
        // signature is that of NSView's initializer.
        let view: Retained<InputView> = unsafe { msg_send![super(allocated), initWithFrame: content] };
        view.setLayer(Some(&layer));
        view.setWantsLayer(true);
        // SAFETY: the view owns the area and implements all three tracking selectors.
        let tracking = unsafe {
            NSTrackingArea::initWithRect_options_owner_userInfo(
                NSTrackingArea::alloc(), view.bounds(),
                Tracking::MouseMoved | Tracking::MouseEnteredAndExited | Tracking::ActiveInKeyWindow | Tracking::InVisibleRect,
                Some(&view), None,
            )
        };
        view.addTrackingArea(&tracking);
        let (feedback, reports) = std::sync::mpsc::channel();
        let app = Rc::new(RefCell::new(App {
            view,
            layer,
            renderer,
            frames,
            size: (0.0, 0.0, 0.0),
            dirty: true,
            shared,
            last: None,
            serial: 0,
            displayed: 0.,
            feedback,
            reports,
            failure: None,
        }));
        app.borrow().shared.borrow_mut().app = Rc::downgrade(&app);
        Ok(app)
    }
}

/// A child view in a host's window. Dropping it also detaches it.
pub struct Attached {
    state: Rc<RefCell<App>>,
    view: Retained<InputView>,
    _ticks: Ticks,
}

/// Adds a Metal view in the parent's coordinates (points). The host owns
/// the window and runs AppKit's event loop.
pub fn attach(parent: &NSView, rect: NSRect, frames: Box<dyn Frames>) -> Result<Attached, String> {
    let window = parent.window().ok_or("the parent view is not in a window")?;
    let state = App::new(parent.mtm(), rect, frames)?;
    let view = state.borrow().view.clone();
    parent.addSubview(&view);
    if !window.makeFirstResponder(Some(&view)) {
        view.removeFromSuperview();
        return Err("the panel refused keyboard focus".into());
    }
    let ticks = Ticks::new(&state);
    Ok(Attached { state, view, _ticks: ticks })
}

impl Attached {
    pub fn set_frame(&self, rect: NSRect) {
        self.view.setFrame(rect);
    }

    /// Gives Inuit an event that the system delivered to another view: a
    /// mouse press, drag, release, key press or change of the modifiers. A
    /// key reaches the view as if it were the first responder. Use it
    /// where the program that holds the panel keeps events for itself.
    pub fn handle(&self, event: &NSEvent) {
        match event.r#type() {
            NSEventType::LeftMouseDown => self.view.mouseDown(event),
            NSEventType::LeftMouseUp => self.view.mouseUp(event),
            NSEventType::LeftMouseDragged => self.view.mouseDragged(event),
            NSEventType::KeyDown => self.view.keyDown(event),
            NSEventType::FlagsChanged => self.view.flagsChanged(event),
            _ => {}
        }
    }

    /// Gives Inuit a key equivalent, which is Command with another key, that
    /// the system delivered to another view. Returns whether Inuit took it:
    /// it reports every key held with Command before applying any edit.
    pub fn key_equivalent(&self, event: &NSEvent) -> bool {
        self.view.performKeyEquivalent(event)
    }


    /// Returns whether a frame was submitted. Display is asynchronous.
    pub fn draw(&self) -> bool {
        draw(&self.state, 0.)
    }

    /// Makes the next presentation of a frame fail with `error` as the reason,
    /// as it does when Metal gives no command buffer. A test uses it to see
    /// that a frame which was not presented is not drawn and is tried again
    /// without the input being given to the screen twice.
    pub fn fail_next_presentation(&self, error: &str) {
        self.state.borrow_mut().failure = Some(error.to_owned());
    }

    pub fn detach(self) {
        drop(self);
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        self.view.set_pointing_hand(false);
        self.view.removeFromSuperview();
    }
}

enum Ticks {
    Display(Retained<CADisplayLink>),
    Timer(Retained<NSTimer>),
}

impl Ticks {
    fn new(state: &Rc<RefCell<App>>) -> Self {
        if objc2::available!(macos = 14.0) {
            let view = &state.borrow().view;
            // SAFETY: InputView implements the one-argument selector above.
            // Only the main run loop can call it, including during live resize.
            unsafe {
                let link = view.displayLinkWithTarget_selector(view, objc2::sel!(inuitDisplayTick:));
                link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), &NSRunLoopCommonModes);
                Self::Display(link)
            }
        } else {
            let weak = Rc::downgrade(state);
            Self::Timer(ticker(move || {
                if let Some(state) = weak.upgrade() { draw(&state, 0.); }
            }))
        }
    }
}

impl Drop for Ticks {
    fn drop(&mut self) {
        match self {
            Self::Display(link) => link.invalidate(),
            Self::Timer(timer) => timer.invalidate(),
        }
    }
}

fn ticker(tick: impl Fn() + 'static) -> Retained<NSTimer> {
    let block = RcBlock::new(move |_: NonNull<NSTimer>| tick());
    // SAFETY: AppKit copies the block and runs it on the main run loop only.
    unsafe {
        let timer = NSTimer::timerWithTimeInterval_repeats_block(TICK, true, &block);
        NSRunLoop::mainRunLoop().addTimer_forMode(&timer, &NSRunLoopCommonModes);
        timer
    }
}

impl Window {
    /// Shows the window on the screen until it is closed, with its close
    /// button or, by default, with Escape. This does not return until then.
    pub fn run(self) -> Result<(), String> {
        let ns_app = self.ns_app.clone();
        let number = self.window.windowNumber();
        self.window.makeKeyAndOrderFront(None);
        // The view takes the keyboard: it is the first responder, so AppKit
        // sends it every key, and the system's text input works through it.
        self.window.makeFirstResponder(Some(&self.text_input()));
        let _ticks = Ticks::new(&self.state);
        // A closed window stops receiving display link ticks.
        let timer = ticker(move || {
            if !self.window.isVisible() {
                self.ns_app.terminate(None);
            }
        });

        ns_app.finishLaunching();
        ns_app.activate();
        eprintln!("inuit: window {number}");
        ns_app.run();
        timer.invalidate();
        Ok(())
    }

    /// Changes the size of the window's content, in points. The screen is
    /// laid out again at the new size by the next draw.
    pub fn resize(&self, size: (f32, f32)) {
        self.window.setContentSize(NSSize { width: size.0 as f64, height: size.1 as f64 });
    }

    /// The device pixels of the window for each point of its content.
    pub fn scale(&self) -> f32 {
        self.window.backingScaleFactor() as f32
    }

    /// Gives an event to the window as a running window receives it: mouse
    /// presses and releases arrive separately, a key reaches the view that
    /// is the first responder, where the system's text input reads it, and a
    /// change of the modifiers reaches it as well.
    pub fn handle(&self, event: &NSEvent) {
        let view = self.text_input();
        match event.r#type() {
            NSEventType::LeftMouseDown => view.mouseDown(event),
            NSEventType::LeftMouseUp => view.mouseUp(event),
            NSEventType::LeftMouseDragged => view.mouseDragged(event),
            NSEventType::KeyDown => view.keyDown(event),
            NSEventType::FlagsChanged => view.flagsChanged(event),
            _ => {}
        }
    }

    /// The view that takes the keyboard, which the system's text input sends
    /// its text to as the methods of `NSTextInputClient`. A test can send it
    /// what an input method sends.
    pub fn text_input(&self) -> Retained<InputView> {
        Retained::clone(&self.state.borrow().view)
    }

    /// Returns whether a frame was submitted. Display is asynchronous.
    pub fn draw(&self) -> bool {
        draw(&self.state, 0.)
    }
}

/// Opens a window that shows a screen, and does not return until the window
/// is closed. It must be called on the main thread.
pub fn show(options: Options, frames: Box<dyn Frames>) -> Result<(), String> {
    Window::open(options, frames)?.run()
}

/// Looks for a reason to draw the screen, and draws it into a drawable.
/// Returns whether it drew.
fn draw(state: &Rc<RefCell<App>>, predicted: f64) -> bool {
    let Ok(mut guard) = state.try_borrow_mut() else { return false };
    let app = &mut *guard;
    // Metal can call on any thread, out of order. Deliver even on idle ticks.
    for (time, actual) in app.reports.try_iter() {
        let displayed = inuit_inaug::clock_confirm(time.now, app.displayed, actual);
        if let Some(at) = displayed {
            app.displayed = at;
        }
        app.frames.presentation(time, displayed);
    }
    let Some(window) = app.view.window() else { return false };
    let content = app.view.bounds();
    let (width, height) = (content.size.width as f32, content.size.height as f32);
    let scale = window.backingScaleFactor() as f32;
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
    if !app.dirty && app.shared.borrow().input.is_empty() && !app.frames.needs_frame() {
        return false;
    }
    app.dirty = false;
    let Some(drawable) = app.layer.nextDrawable() else {
        // Every drawable is still on the screen. The next tick draws.
        app.dirty = true;
        return false;
    };
    let mut shared = app.shared.borrow_mut();
    let input = std::mem::take(&mut shared.input);
    let repeats = std::mem::take(&mut shared.repeats);
    #[cfg(feature = "macos-wheel-origin")]
    let wheel_lines = shared.wheel_lines.as_mut().map(std::mem::take);
    drop(shared);
    #[cfg(feature = "macos-wheel-origin")]
    if let Some(lines) = wheel_lines {
        app.frames.macos_wheel_lines(lines);
    }
    let mut failure = app.failure.take();
    let mut commands = None;
    let renderer = &app.renderer;
    app.serial += 1;
    let now = CACurrentMediaTime();
    let time = FrameTime { id: app.serial, now, target: inuit_inaug::clock_target(now, predicted) };
    app.frames.frame_time(time);
    let drawn = app.frames.frame_with_repeats(width, height, scale, &input, &repeats, &mut |source| {
        if failure.is_some() || commands.is_some() { return; }
        if objc2::available!(macos = 10.15.4) {
            let feedback = app.feedback.clone();
            let handler = RcBlock::new(move |shown: NonNull<ProtocolObject<dyn MTLDrawable>>| {
                // SAFETY: Metal lends this drawable for the duration of its callback.
                let actual = unsafe { shown.as_ref() }.presentedTime();
                let _ = feedback.send((time, actual));
            });
            // SAFETY: Metal copies the block before returning. It captures only
            // the channel sender and numeric timing, never the view or drawable.
            unsafe { drawable.addPresentedHandler(RcBlock::as_ptr(&handler)) };
        }
        match renderer.present(&source, &drawable.texture(), drawable.as_ref(), pixels_w, pixels_h) {
            Ok(shown) => commands = Some(shown),
            Err(error) => failure = Some(error),
        }
    });
    let submitted = commands.is_some();
    if submitted { app.last = commands; } else { app.frames.presentation(time, None); }
    // The program has applied the input. What it now reports of its field is
    // what the system's text input is told, in place of what the view said
    // would change.
    app.shared.borrow_mut().editing = Editing::reported(app.frames.field().unwrap_or_default());
    app.sync_escape();
    if let Some(error) = failure.clone().or(drawn.err()) {
        eprintln!("inuit: {error}");
        if app.shared.borrow().standalone {
            NSApplication::sharedApplication(app.view.mtm()).terminate(None);
        }
        // The program was given the input, so the input is not given again.
        // A frame that was made and not presented is tried again on the next
        // tick; a frame the program refused is not.
        app.dirty = failure.is_some();
        return false;
    }
    if !submitted { return false; }
    app.view.set_pointing_hand(app.frames.pointing_hand());
    app.view.publish_controls(app.frames.accessibility());
    app.shared.borrow_mut().caret = app.frames.caret_rect().map(|(x, y, w, h)| NSRect {
        origin: NSPoint { x: (x / scale) as f64, y: (height - (y + h) / scale) as f64 },
        size: NSSize { width: (w / scale) as f64, height: (h / scale) as f64 },
    });
    true
}
