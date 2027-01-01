//! The view on iOS and Mac Catalyst: UIKit, Metal and the events a view
//! receives.
//!
//! Inuit makes a view of its own and adds it to a view of the program over a
//! rectangle. The layer of that view is the Metal layer, and the screen is drawn
//! into it by Metal. No window is made, and no view library and no graphics
//! library sits between Inuit and the system: the calls here are the ones a
//! program written against UIKit and Metal makes.
//!
//! The view knows nothing about how a screen is made. When something changed,
//! such as a resize, a touch or a key, it asks the program for the drawing
//! records of the next frame and gives them to Metal. What a person did reaches
//! the program as a list of [`Input`], in the words of `inuit-window`, which are
//! the same on a desktop and on a phone.
//!
//! Typing goes through the system's own text input. The view is a text input of
//! UIKit, so the keyboard of the phone works in it, and an input method that
//! composes text from several strokes, as the Chinese and Japanese input methods
//! do, shows what it is composing in the field until the text is confirmed. The
//! view keeps no text of its own: it hands whatever the system gives it to the
//! program as an [`Input`], and the program keeps the state of the field. The
//! keyboard asks a text input about its text, and the view answers with what
//! the screen says about the focused field immediately after each edit.
//!
//! A plain view around it is an accessibility container with one element for
//! each control of the screen, with the name, the value, the state and the
//! place of the control. After each frame the elements are given what the frame
//! says about the controls, and VoiceOver presses a control through the action
//! of the last frame.

use crate::screen::{Pending, Screen, Update, speech, voice_over};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use inuit_core::edit::Move;
use inuit_core::tree::Role;
use inuit_window::{Field, Frames, Input, Key};
use objc2::rc::{Retained, Weak as ObjcWeak};
use objc2::runtime::{AnyClass, AnyObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, sel, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{
    NSArray, NSComparisonResult, NSInteger, NSNumber, NSProcessInfo, NSRunLoop, NSRunLoopCommonModes, NSRange, NSSet, NSString,
};
use objc2_ui_kit::{UIGestureRecognizerState, UIPanGestureRecognizer, UIScrollTypeMask, UITouchType};
use objc2_ui_kit::{
    NSObjectUIAccessibility, NSObjectUIAccessibilityContainer, UIAccessibilityConvertFrameToScreenCoordinates, UIAccessibilityElement, UIAccessibilityIdentification, UIAccessibilityLayoutChangedNotification,
    UIAccessibilityPostNotification, UIAccessibilityScreenChangedNotification, UIAccessibilityTraitButton, UIAccessibilityTraitNone,
    UIAccessibilityTraitHeader, UIAccessibilityTraitImage, UIAccessibilityTraitLink, UIAccessibilityTraitNotEnabled,
    UIAccessibilityTraitSearchField, UIAccessibilityTraitStaticText,
};
use objc2_metal::{MTLCommandBuffer, MTLPixelFormat};
use objc2_quartz_core::{CADisplayLink, CAMetalDrawable, CAMetalLayer};
use objc2_ui_kit::{
    UIEvent, UIKey, UIKeyInput, UIKeyModifierFlags, UIKeyboardHIDUsage, UIPasteboard, UIPressesEvent, UIPress, UITextInput, UITextInputDelegate, UITextInputTraits,
    NSWritingDirection, UIKeyCommand, UITextInputStringTokenizer, UITextInputTokenizer, UITextLayoutDirection, UITextPosition, UITextRange,
    UITextSelectionRect, UITextStorageDirection, UITouch, UIView, UIViewAutoresizing,
};

// A place in the text of a field, as the keyboard asks for it. Inuit keeps no
// text of its own in the view: a place is a number of UTF-16 units into the text
// of the field that has the focus, as the screen reported it.
define_class!(
    #[unsafe(super = UITextPosition)]
    #[thread_kind = MainThreadOnly]
    #[name = "InuitPosition"]
    #[ivars = usize]
    struct Place;
);

// A range of the text of a field, as the keyboard asks for it: a start and an
// end, each a place. UIKit reads a range through `start`, `end` and `isEmpty`,
// which the class answers from its two places.
define_class!(
    #[unsafe(super = UITextRange)]
    #[thread_kind = MainThreadOnly]
    #[name = "InuitRange"]
    #[ivars = (Retained<Place>, Retained<Place>)]
    struct Span;

    impl Span {
        #[unsafe(method_id(start))]
        fn start(&self) -> Retained<UITextPosition> {
            self.ivars().0.clone().into_super()
        }

        #[unsafe(method_id(end))]
        fn end(&self) -> Retained<UITextPosition> {
            self.ivars().1.clone().into_super()
        }

        #[unsafe(method(isEmpty))]
        fn is_empty(&self) -> bool {
            let (start, end) = self.ivars();
            start.ivars() == end.ivars()
        }
    }
);

/// Presses a control from its element. The screen presses the control in its
/// next frame, so that frame is started now. An input also takes the keyboard
/// as one that was tapped does, so that a screen reader can type into it.
fn press(control: &Rc<dyn Fn()>, shared: &Weak<RefCell<Shared>>, input: bool) {
    control();
    if let Some(shared) = shared.upgrade() {
        shared.borrow_mut().tapped |= input;
        shared.borrow_mut().data_pending = true;
        wake(&shared);
    }
}

/// What the view shares with what draws it.
#[derive(Default)]
pub struct Shared {
    /// What came in through the view since the last frame.
    input: Vec<Input>,
    /// Whether the screen has to be drawn again.
    dirty: bool,
    /// New host data must reach the field before the next edit. Otherwise
    /// an echo of the previous key can overwrite the next one at draw time.
    data_pending: bool,
    /// Where the caret was at the last frame, in points of the view from its
    /// top left corner.
    caret: Option<CGRect>,
    /// What draws the screen, for as long as it exists.
    drawer: Weak<RefCell<App>>,
    /// The delegate the keyboard sets on the view. The system keeps the view
    /// weakly there, and the view keeps the delegate weakly here.
    delegate: ObjcWeak<ProtocolObject<dyn UITextInputDelegate>>,
    /// The focused field as the screen reported it after the last edit or frame.
    field: Option<Field>,
    /// The reader key of the control that has the focus after the last frame that
    /// was drawn, or none. VoiceOver is told when the focus moves to another
    /// control.
    focused: Option<String>,
    /// One element for each control of the last frame that was drawn, in
    /// reading order with the reader key and the name of its control.
    elements: Vec<(String, String, Retained<Element>)>,
    /// Whether a touch landed on the view since the last frame that was drawn.
    /// The software keyboard comes up after such a frame and not when a screen
    /// opens with a field already focused.
    tapped: bool,
    /// A touch that began and did not end: where it began, in points of the
    /// view, and the scale of the view then. It is a tap if it ends without
    /// having moved.
    touch: Option<(f32, f32, f32)>,
    /// A drag that ended with speed and goes on slowing down.
    fling: Option<Fling>,
}

/// A drag that ended with speed: how fast the content moves, in points a
/// second, and the point it moves from, in device pixels.
struct Fling {
    finger: bool,
    velocity: (f32, f32),
    at: (f32, f32),
    last: std::time::Instant,
}

fn on_mac() -> bool {
    let process = NSProcessInfo::processInfo();
    process.isMacCatalystApp() || process.isiOSAppOnMac()
}

fn scroll(finger: bool, (x, y): (f32, f32), dx: f32, dy: f32) -> Input {
    if finger {
        Input::FingerScroll { x, y, dx, dy }
    } else {
        Input::Scroll { x, y, dx, dy }
    }
}

impl Shared {
    fn take_pending(&mut self, size: (f32, f32, f32)) -> Pending {
        Pending {
            size,
            input: std::mem::take(&mut self.input),
            data: std::mem::take(&mut self.data_pending),
        }
    }

    /// Moves the screen on by a fling for the time that passed since the last
    /// frame, a little slower each time. Returns whether the fling goes on.
    fn flown(&mut self) -> bool {
        let Some(fling) = &mut self.fling else { return false };
        let now = std::time::Instant::now();
        let dt = now.saturating_duration_since(fling.last).as_secs_f32().min(0.1);
        fling.last = now;
        let (vx, vy) = fling.velocity;
        let (dx, dy) = (vx * dt, vy * dt);
        // As a scroll view of the system slows a fling: a little slower on every millisecond.
        let decay = 0.998_f32.powf(dt * 1000.0);
        fling.velocity = (vx * decay, vy * decay);
        self.dirty = true;
        if fling.velocity.0.hypot(fling.velocity.1) > 30.0 {
            self.input.push(scroll(fling.finger, fling.at, dx, dy));
            return true;
        }
        // The fling is over, and nothing is hovered any more.
        self.fling = None;
        self.input.push(Input::Hover(None));
        false
    }
}

// One control of the screen, as VoiceOver reads and presses it. The element is
// the same object while the screen draws the same reader control, so it
// keeps what the last frame said in cells that a later frame changes: the
// action of the control, whether it is disabled and whether it has the focus. A control that is gone
// takes its action with it, so an element that VoiceOver still holds presses
// nothing.
define_class!(
    #[unsafe(super = UIAccessibilityElement)]
    #[thread_kind = MainThreadOnly]
    #[name = "InuitControl"]
    #[ivars = (RefCell<Option<Rc<dyn Fn()>>>, Cell<bool>, Cell<bool>)]
    struct Element;

    impl Element {
        /// Whether the control has the focus of the keyboard. UIKit asks an
        /// element this when a test or a screen reader looks for the field that
        /// takes the typing.
        #[unsafe(method(accessibilityElementIsFocused))]
        fn is_focused(&self) -> bool {
            self.ivars().2.get()
        }

        #[unsafe(method(accessibilityActivate))]
        fn activate(&self) -> bool {
            // A disabled control does nothing when it is activated, nor does a
            // control that is gone.
            let (activate, disabled, _) = self.ivars();
            // The action is taken out before it runs: it can lead to a frame
            // that gives the element another action.
            let action = activate.borrow().clone();
            if !disabled.get() && let Some(action) = action {
                action();
                true
            } else {
                false
            }
        }
    }
);

// The view that draws a screen. Its layer is the one Metal draws into, and it
// takes touches and keys: it is a text input of UIKit, so the system's own text
// input works in it.
//
// The view keeps no text. Whatever the system hands it goes into the shared
// list, and the program that keeps the state of the fields decides what it
// means.
define_class!(
    #[unsafe(super = UIView)]
    #[thread_kind = MainThreadOnly]
    #[name = "InuitView"]
    #[ivars = Rc<RefCell<Shared>>]
    pub struct InuitView;

    impl InuitView {
        #[unsafe(method(layerClass))]
        fn layer_class() -> &'static AnyClass {
            CAMetalLayer::class()
        }

        #[unsafe(method(canBecomeFirstResponder))]
        fn can_become_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(didMoveToWindow))]
        fn did_move_to_window(&self) {
            unsafe { msg_send![super(self), didMoveToWindow] }
            // A view that was attached before its parent was in a window draws
            // when it arrives in one.
            if self.window().is_some() {
                wake(&self.ivars());
            }
        }

        #[unsafe(method(layoutSubviews))]
        fn layout_subviews(&self) {
            unsafe { msg_send![super(self), layoutSubviews] }
            wake(&self.ivars());
        }

        #[unsafe(method(touchesBegan:withEvent:))]
        fn touches_began(&self, touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            // A new touch ends a fling at once. A point of the view has its origin
            // at the top left corner, with y going down, as a point of the screen
            // does. It is in points here and in device pixels on the screen.
            let scale = self.display_scale() as f32;
            let mut shared = self.ivars().borrow_mut();
            shared.fling = None;
            if let Some(touch) = touches.iter().next() {
                if shared.touch.is_none() {
                    let point = touch.locationInView(Some(self));
                    shared.touch = Some((point.x as f32, point.y as f32, scale));
                }
            }
        }

        #[unsafe(method(touchesEnded:withEvent:))]
        fn touches_ended(&self, _touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            // A touch that ended without having moved is a tap. A touch that
            // moved was taken by the drag and cancelled.
            let mut shared = self.ivars().borrow_mut();
            if let Some((x, y, scale)) = shared.touch.take() {
                shared.input.push(Input::Tap(x * scale, y * scale));
                shared.tapped = true;
                shared.dirty = true;
            }
            drop(shared);
            wake(&self.ivars());
        }

        #[unsafe(method(touchesCancelled:withEvent:))]
        fn touches_cancelled(&self, _touches: &NSSet<UITouch>, _event: Option<&UIEvent>) {
            // The drag took the touch, or the system took it away. It is no tap.
            self.ivars().borrow_mut().touch = None;
        }

        #[unsafe(method(inuitPan:))]
        fn pan(&self, gesture: &UIPanGestureRecognizer) {
            // A finger that drags, a mouse that drags and a wheel or a trackpad
            // that scrolls all move the content with them: a movement up the
            // screen shows what lies below.
            let scale = self.display_scale() as f32;
            let at = gesture.locationInView(Some(self));
            let moved = gesture.translationInView(Some(self));
            gesture.setTranslation_inView(CGPoint::ZERO, Some(self));
            let at = (at.x as f32 * scale, at.y as f32 * scale);
            // On a Mac even a drag UIKit reports as direct comes from a pointer.
            let finger = gesture.allowedScrollTypesMask().is_empty() && !on_mac();
            self.push(scroll(finger, at, -(moved.x as f32), -(moved.y as f32)));
            let mut shared = self.ivars().borrow_mut();
            shared.fling = None;
            match gesture.state() {
                UIGestureRecognizerState::Ended => {
                    // The drag ended with speed, so it goes on slowing down.
                    let speed = gesture.velocityInView(Some(self));
                    shared.fling = Some(Fling { finger, velocity: (-(speed.x as f32), -(speed.y as f32)), at, last: std::time::Instant::now() });
                }
                UIGestureRecognizerState::Cancelled | UIGestureRecognizerState::Failed => {}
                _ => return,
            }
            // The finger left: nothing is hovered.
            shared.input.push(Input::Hover(None));
            shared.dirty = true;
        }

        #[unsafe(method(pressesBegan:withEvent:))]
        fn presses_began(&self, presses: &NSSet<UIPress>, event: &UIPressesEvent) {
            // Command-A and Command-V are read here. Every other key goes
            // through the system's text input, which hands back text, or the
            // composition of an input method.
            if !self.keys(event) {
                unsafe { msg_send![super(self), pressesBegan: presses, withEvent: event] }
            }
        }

        // UIKit keeps Tab for moving between its controls, and a view that
        // only reads presses never receives it. The screen of Inuit is one
        // control to the system, and the program moves inside the screen, so
        // the view claims Tab as a key command. With and without Shift, the
        // screen hears the same key.
        #[unsafe(method_id(keyCommands))]
        #[allow(non_snake_case)]
        fn keyCommands(&self) -> Retained<NSArray<UIKeyCommand>> {
            // SAFETY: each selector is one the view answers, and each command
            // takes the key it names.
            unsafe {
                let tab = NSString::from_str("\t");
                NSArray::from_retained_slice(&[
                    UIKeyCommand::commandWithTitle_image_action_input_modifierFlags_propertyList(
                        &NSString::from_str("Next control"),
                        None,
                        sel!(inuitTab:),
                        &tab,
                        UIKeyModifierFlags::empty(),
                        None,
                        self.mtm(),
                    ),
                    UIKeyCommand::commandWithTitle_image_action_input_modifierFlags_propertyList(
                        &NSString::from_str("Previous control"),
                        None,
                        sel!(inuitTab:),
                        &tab,
                        UIKeyModifierFlags::Shift,
                        None,
                        self.mtm(),
                    ),
                ])
            }
        }

        #[unsafe(method(inuitTab:))]
        fn key_tab(&self, _command: &UIKeyCommand) {
            self.push(Input::Key(Key::Tab));
        }

        // The display link of the screen calls this once for each frame of the
        // display while the screen has something to draw.
        #[unsafe(method(inuitDisplayLink:))]
        fn display_link(&self, _link: &CADisplayLink) {
            // The shared state is not borrowed while the screen is drawn: a
            // program may change the frame from inside an event.
            let state = self.ivars().borrow().drawer.upgrade();
            let drew = state.is_some_and(|state| draw(&state));
            if drew {
                self.take_keyboard();
            }
        }
    }

    // SAFETY: `UIKeyInput` has no safety requirements beyond those of its
    // methods.
    unsafe impl UIKeyInput for InuitView {
        #[unsafe(method(hasText))]
        fn has_text(&self) -> bool {
            // The keyboard offers its delete key to a text that has characters.
            self.ivars().borrow().field.as_ref().is_some_and(|field| !field.text.is_empty())
        }

        #[unsafe(method(insertText:))]
        fn insert_text(&self, text: &NSString) {
            self.typed(text);
        }

        #[unsafe(method(deleteBackward))]
        fn delete_backward(&self) {
            self.edit(Input::Key(Key::Backspace));
        }
    }

    // SAFETY: The view inherits NSObject, which answers the protocol.
    unsafe impl NSObjectProtocol for InuitView {}

    // SAFETY: `UITextInputTraits` has no safety requirements. The view sets none
    // of the traits, so UIKit uses its own defaults for the keyboard.
    unsafe impl UITextInputTraits for InuitView {}

    // SAFETY: `UITextInput` has no safety requirements beyond those of the
    // methods, each of which checks what it is given.
    unsafe impl UITextInput for InuitView {
        #[unsafe(method_id(textInRange:))]
        #[allow(non_snake_case)]
        fn textInRange(&self, range: &UITextRange) -> Option<Retained<NSString>> {
            self.text_in(range)
        }

        #[unsafe(method(replaceRange:withText:))]
        fn replace_range(&self, range: &UITextRange, text: &NSString) {
            let (start, end) = bounds(range);
            self.edit(Input::Replace { range: start..end, text: text.to_string() });
        }

        #[unsafe(method_id(selectedTextRange))]
        #[allow(non_snake_case)]
        fn selectedTextRange(&self) -> Option<Retained<UITextRange>> {
            // The program keeps the selection, and the screen reports its two ends.
            let (start, end) = self.field().map_or((0, 0), |field| (field.anchor.min(field.caret), field.anchor.max(field.caret)));
            Some(self.span(start, end))
        }

        #[unsafe(method(setSelectedTextRange:))]
        fn set_selected_text_range(&self, selected: Option<&UITextRange>) {
            if let Some(range) = selected {
                let (anchor, caret) = bounds(range);
                self.edit(Input::Select { anchor, caret });
            }
        }

        #[unsafe(method_id(markedTextRange))]
        #[allow(non_snake_case)]
        fn markedTextRange(&self) -> Option<Retained<UITextRange>> {
            // The screen reports the range an input method is composing.
            self.field().and_then(|field| field.marked).map(|(start, end)| self.span(start, end))
        }

        #[unsafe(method_id(markedTextStyle))]
        #[allow(non_snake_case)]
        fn markedTextStyle(&self) -> Option<Retained<objc2_foundation::NSDictionary<objc2_foundation::NSAttributedStringKey, objc2::runtime::AnyObject>>> {
            None
        }

        #[unsafe(method(setMarkedTextStyle:))]
        fn set_marked_text_style(&self, _style: Option<&objc2_foundation::NSDictionary<objc2_foundation::NSAttributedStringKey, objc2::runtime::AnyObject>>) {}

        #[unsafe(method(setMarkedText:selectedRange:))]
        fn set_marked_text(&self, marked_text: Option<&NSString>, selected: NSRange) {
            let text = marked_text.map(|text| text.to_string()).unwrap_or_default();
            if text.is_empty() {
                // An input method that sets no text stops composing, and what
                // it composed stays in the field as it is.
                self.edit(Input::Unmarked);
                return;
            }
            let end = selected.location.saturating_add(selected.length);
            self.edit(Input::Marked { text, selected: selected.location..end });
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.edit(Input::Unmarked);
        }

        #[unsafe(method_id(beginningOfDocument))]
        #[allow(non_snake_case)]
        fn beginningOfDocument(&self) -> Retained<UITextPosition> {
            self.position(0)
        }

        #[unsafe(method_id(endOfDocument))]
        #[allow(non_snake_case)]
        fn endOfDocument(&self) -> Retained<UITextPosition> {
            self.position(self.length())
        }

        #[unsafe(method_id(textRangeFromPosition:toPosition:))]
        #[allow(non_snake_case)]
        fn textRangeFromPosition_toPosition(&self, from: &UITextPosition, to: &UITextPosition) -> Option<Retained<UITextRange>> {
            self.text_between(from, to)
        }

        #[unsafe(method_id(positionFromPosition:offset:))]
        #[allow(non_snake_case)]
        fn positionFromPosition_offset(&self, position: &UITextPosition, offset: NSInteger) -> Option<Retained<UITextPosition>> {
            self.shifted(position, offset)
        }

        #[unsafe(method_id(positionFromPosition:inDirection:offset:))]
        #[allow(non_snake_case)]
        fn positionFromPosition_inDirection_offset(&self, position: &UITextPosition, direction: UITextLayoutDirection, offset: NSInteger) -> Option<Retained<UITextPosition>> {
            let backward = direction == UITextLayoutDirection::Left || direction == UITextLayoutDirection::Up;
            self.shifted(position, if backward { -offset } else { offset })
        }

        #[unsafe(method(comparePosition:toPosition:))]
        fn compare(&self, position: &UITextPosition, other: &UITextPosition) -> NSComparisonResult {
            match at(position).cmp(&at(other)) {
                std::cmp::Ordering::Less => NSComparisonResult::Ascending,
                std::cmp::Ordering::Equal => NSComparisonResult::Same,
                std::cmp::Ordering::Greater => NSComparisonResult::Descending,
            }
        }

        #[unsafe(method(offsetFromPosition:toPosition:))]
        fn offset(&self, from: &UITextPosition, to: &UITextPosition) -> NSInteger {
            at(to) as NSInteger - at(from) as NSInteger
        }

        #[unsafe(method_id(inputDelegate))]
        #[allow(non_snake_case)]
        fn inputDelegate(&self) -> Option<Retained<ProtocolObject<dyn UITextInputDelegate>>> {
            self.ivars().borrow().delegate.load()
        }

        #[unsafe(method(setInputDelegate:))]
        fn set_input_delegate(&self, delegate: Option<&ProtocolObject<dyn UITextInputDelegate>>) {
            self.ivars().borrow_mut().delegate = delegate.map(ObjcWeak::from).unwrap_or_default();
        }

        #[unsafe(method_id(tokenizer))]
        #[allow(non_snake_case)]
        fn tokenizer(&self) -> Retained<ProtocolObject<dyn UITextInputTokenizer>> {
            // The tokenizer UIKit provides breaks the text of the field that has
            // the focus, which is what the view answers with.
            ProtocolObject::from_retained(unsafe {
                UITextInputStringTokenizer::initWithTextInput(UITextInputStringTokenizer::alloc(self.mtm()), AsRef::<UIView>::as_ref(self).as_ref())
            })
        }

        #[unsafe(method_id(positionWithinRange:farthestInDirection:))]
        #[allow(non_snake_case)]
        fn positionWithinRange_farthestInDirection(&self, range: &UITextRange, direction: UITextLayoutDirection) -> Option<Retained<UITextPosition>> {
            self.position_within(range, direction)
        }

        #[unsafe(method_id(characterRangeByExtendingPosition:inDirection:))]
        #[allow(non_snake_case)]
        fn characterRangeByExtendingPosition_inDirection(&self, position: &UITextPosition, direction: UITextLayoutDirection) -> Option<Retained<UITextRange>> {
            self.character_range(position, direction)
        }

        #[unsafe(method(baseWritingDirectionForPosition:inDirection:))]
        fn base_writing_direction(&self, _position: &UITextPosition, _direction: UITextStorageDirection) -> NSWritingDirection {
            NSWritingDirection::Natural
        }

        #[unsafe(method(setBaseWritingDirection:forRange:))]
        fn set_base_writing_direction(&self, _direction: NSWritingDirection, _range: &UITextRange) {}

        #[unsafe(method(firstRectForRange:))]
        fn first_rect(&self, _range: &UITextRange) -> CGRect {
            // The candidates of an input method appear beside the caret. UIKit
            // takes the rectangle in the coordinates of this view, as it does
            // the caret. Where the program has said nothing, they appear over
            // the view itself.
            self.ivars().borrow().caret.unwrap_or(self.bounds())
        }

        #[unsafe(method(caretRectForPosition:))]
        fn caret_rect(&self, _position: &UITextPosition) -> CGRect {
            self.ivars().borrow().caret.unwrap_or(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(0.0, 0.0)))
        }

        #[unsafe(method_id(selectionRectsForRange:))]
        #[allow(non_snake_case)]
        fn selectionRectsForRange(&self, _range: &UITextRange) -> Retained<NSArray<UITextSelectionRect>> {
            // The screen reports where the caret is and not where a selection
            // lies, so the view has no rectangle of a selection to give.
            NSArray::from_slice(&[])
        }

        #[unsafe(method_id(closestPositionToPoint:))]
        #[allow(non_snake_case)]
        fn closestPositionToPoint(&self, _point: CGPoint) -> Option<Retained<UITextPosition>> {
            // A touch on the screen reaches the program as a tap, which gives
            // the focus to the field it is on. The view has no place of its own
            // to offer for the point.
            Some(self.position(self.length()))
        }

        #[unsafe(method_id(closestPositionToPoint:withinRange:))]
        #[allow(non_snake_case)]
        fn closestPositionToPoint_withinRange(&self, point: CGPoint, _range: &UITextRange) -> Option<Retained<UITextPosition>> {
            self.closest()
        }

        #[unsafe(method_id(characterRangeAtPoint:))]
        #[allow(non_snake_case)]
        fn characterRangeAtPoint(&self, _point: CGPoint) -> Option<Retained<UITextRange>> {
            None
        }
    }
);

impl InuitView {
    // UIKit can leave a Metal-backed view at 1× even on a Retina display.
    // The window, not the view's backing store, identifies the current screen.
    fn display_scale(&self) -> f64 {
        self.window().map_or_else(|| self.contentScaleFactor(), |window| window.screen().nativeScale())
    }

    /// Text the keyboard or an input method confirmed, which goes into the field
    /// that has the focus.
    fn typed(&self, text: &NSString) {
        // The return key of the keyboard arrives as a newline, which is a key
        // that gives no text.
        let text = text.to_string();
        if text == "\n" {
            self.edit(Input::Key(Key::Enter));
        } else {
            self.edit(Input::Text(text));
        }
    }

    /// The text a range of the field that has the focus names, in UTF-16 units.
    fn text_in(&self, range: &UITextRange) -> Option<Retained<NSString>> {
        let text = self.field()?.text;
        let (start, end) = bounds(range);
        let units: Vec<u16> = text.encode_utf16().collect();
        if end > units.len() || start > end {
            return None;
        }
        Some(NSString::from_str(&String::from_utf16_lossy(&units[start..end])))
    }

    /// The range between two places, when both are inside the text the view
    /// answers with.
    fn text_between(&self, from: &UITextPosition, to: &UITextPosition) -> Option<Retained<UITextRange>> {
        let (start, end) = (at(from), at(to));
        if start > self.length() || end > self.length() {
            return None;
        }
        Some(self.span(start.min(end), start.max(end)))
    }

    /// The place of a range that lies farthest in a direction.
    fn position_within(&self, range: &UITextRange, direction: UITextLayoutDirection) -> Option<Retained<UITextPosition>> {
        let (start, end) = bounds(range);
        let first = direction == UITextLayoutDirection::Left || direction == UITextLayoutDirection::Up;
        Some(self.position(if first { start } else { end }))
    }

    /// The place the view answers a point with: the end of the text of the
    /// field that has the focus. A tap reaches the program as itself, so the
    /// view offers no nearer place for the point.
    fn closest(&self) -> Option<Retained<UITextPosition>> {
        // A touch on the screen reaches the program as a tap, which gives the
        // focus to the field it is on. The view has no place of its own to
        // offer for the point.
        Some(self.position(self.length()))
    }

    /// A range of no length at a place.
    fn character_range(&self, position: &UITextPosition, _direction: UITextLayoutDirection) -> Option<Retained<UITextRange>> {
        let at = at(position);
        Some(self.span(at, at))
    }

    /// Takes the keyboard after a frame that followed a touch on the view and
    /// found a field focused, and gives it up after a frame that found none.
    ///
    /// The program keeps the focus, and the screen says whether a field has it
    /// by showing a caret. A screen that opens with a field already focused
    /// shows its caret and raises no keyboard. The keyboard of a phone comes
    /// up when a tap lands on the view while a field has the focus, and it goes
    /// away when the field loses the focus. A screen with no field to type in
    /// never raises it.
    ///
    /// On a Mac, where the app runs as Mac Catalyst, the view takes the keyboard
    /// as soon as a field has the focus: a Mac has no software keyboard to
    /// raise, and a key of its keyboard reaches the screen at once.
    fn take_keyboard(&self) {
        let (focused, tapped) = {
            let mut shared = self.ivars().borrow_mut();
            (shared.field.is_some(), std::mem::take(&mut shared.tapped))
        };
        if !focused && self.isFirstResponder() {
            self.resignFirstResponder();
        } else if focused && (tapped || on_mac()) && !self.isFirstResponder() {
            self.becomeFirstResponder();
        }
    }

    /// Gives the view one element for each control of the frame that was
    /// drawn, and tells VoiceOver what changed.
    ///
    /// An element stays the same object while the screen draws a control with
    /// the same reader key and name, and it is given what the last frame
    /// says about the control: its value, its state, its place and its action.
    /// So VoiceOver keeps its place on a control while the screen is drawn
    /// again, and an element presses the control as the screen has it now. A
    /// control that is gone takes its action with it, even if its replacement
    /// has the same name. VoiceOver is told that the layout changed when a
    /// control appeared, moved or went away, and it is told to move to a control that
    /// the focus came to. It is told nothing after a frame that changed neither.
    ///
    /// A text inside a button or an input gets no element: the name of the
    /// control joins the text inside it, and an element of its own would take
    /// the touch from the control, and pressing it would do nothing. Records
    /// with a `label_for` link get no element either. Omit a label's text child
    /// when that link names a button or an input. The control already carries
    /// the label, even when its own name differs.
    ///
    /// The view itself is the element of the field that has the keyboard. It
    /// is the first responder, and a test of the system finds the keyboard only
    /// in an element that is in the tree, so no element made for the field
    /// could take the typing. For as long as the field has the keyboard, the
    /// view is given the name, the text and the place of that field.
    fn publish_controls(&self, frames: &dyn Frames) {
        let controls = frames.accessibility();
        // UIKit takes the drawing view, which is a text input, for an element
        // of its own, and an element holds no elements: the elements belong to
        // the plain view around it, which fills the same rectangle.
        let Some(holder) = self.superview() else { return };
        let mut shared = self.ivars().borrow_mut();
        let mut kept = std::mem::take(&mut shared.elements);
        kept.reverse();
        let mut children: Vec<(String, String, Retained<Element>)> = Vec::with_capacity(controls.len());
        let mut focused = None;
        // The control whose element is this view, because it has the keyboard.
        let mut keyboard = None;
        // The view has the keyboard, or takes it once this frame is drawn:
        // on a phone after a touch on the view, and on a Mac whenever a field
        // has the focus.
        let takes_keyboard = self.isFirstResponder() || shared.tapped || on_mac();
        let mut changed = false;
        for (index, control, pressable) in voice_over(controls) {
            let key = frames.reader_key(index);
            let element = match kept.iter().rposition(|(old, name, _)| old.as_str() == key && name == &control.name) {
                Some(at) => {
                    changed |= at + 1 != kept.len();
                    kept.swap_remove(at).2
                }
                None => {
                    changed = true;
                    let allocated = Element::alloc(self.mtm()).set_ivars((RefCell::new(None), Cell::new(false), Cell::new(false)));
                    // UIKit makes an element only with its container, and refuses the plain initializer.
                    let container: &AnyObject = &holder;
                    // SAFETY: the signature is that of the initializer of UIKit, and this is the main thread.
                    let element: Retained<Element> = unsafe { msg_send![super(allocated), initWithAccessibilityContainer: container] };
                    element.setIsAccessibilityElement(true);
                    element
                }
            };
            {
                let (action, disabled, focused) = element.ivars();
                focused.set(control.focused);
                *action.borrow_mut() = if pressable {
                    let own = Rc::clone(&control.activate);
                    let shared = Rc::downgrade(self.ivars());
                    let input = control.role == Role::Input;
                    Some(Rc::new(move || press(&own, &shared, input)))
                } else {
                    None
                };
                disabled.set(control.disabled);
            }
            element.setAccessibilityIdentifier(Some(&NSString::from_str(&control.path)));
            let (label, value, hint) = speech(control);
            let label = NSString::from_str(&label);
            let value = value.map(NSString::from_str);
            let hint = hint.as_deref().map(NSString::from_str);
            element.setAccessibilityLabel(Some(&label));
            element.setAccessibilityValue(value.as_deref());
            element.setAccessibilityHint(hint.as_deref());
            // The rectangle of a control is in points from the top left of the
            // view, as a frame in the space of the container is.
            let [x, y, w, h] = control.rect.map(f64::from);
            element.setAccessibilityFrameInContainerSpace(CGRect { origin: CGPoint { x, y }, size: CGSize { width: w, height: h } });
            // Do not advertise adjustable actions on a field that only accepts typing.
            // SAFETY: the traits of UIKit are constants that nothing changes.
            let traits = unsafe {
                let mut traits = match (control.semantics.role.as_str(), control.role) {
                    ("link", _) => UIAccessibilityTraitLink,
                    ("heading", _) => UIAccessibilityTraitHeader,
                    ("searchbox", _) => UIAccessibilityTraitSearchField,
                    ("img" | "image", _) | (_, Role::Image) => UIAccessibilityTraitImage,
                    ("button", _) | (_, Role::Button) => UIAccessibilityTraitButton,
                    (_, Role::Text) => UIAccessibilityTraitStaticText,
                    (_, Role::Input) if control.semantics.input_type == "search" => UIAccessibilityTraitSearchField,
                    _ => UIAccessibilityTraitNone,
                };
                if control.disabled {
                    traits |= UIAccessibilityTraitNotEnabled;
                }
                traits
            };
            element.setAccessibilityTraits(traits);
            if control.focused && control.role == Role::Input && takes_keyboard {
                keyboard = Some(children.len());
                let [x, y, w, h] = control.rect.map(f64::from);
                let rect = CGRect { origin: CGPoint { x, y }, size: CGSize { width: w, height: h } };
                self.setAccessibilityLabel(Some(&label), self.mtm());
                self.setAccessibilityValue(value.as_deref(), self.mtm());
                self.setAccessibilityHint(hint.as_deref(), self.mtm());
                self.setAccessibilityTraits(traits, self.mtm());
                self.setAccessibilityIdentifier(Some(&NSString::from_str(&control.path)));
                // The rectangle of the control is in the view. A view is placed on the screen.
                self.setAccessibilityFrame(UIAccessibilityConvertFrameToScreenCoordinates(rect, self), self.mtm());
            }
            if control.focused {
                focused = Some(element.clone());
            }
            children.push((key.into_owned(), control.name.clone(), element));
        }
        // The elements that are left stand for controls that are gone or were
        // replaced, even if a new row has the same name and path.
        changed |= !kept.is_empty();
        for (_, _, element) in kept {
            element.ivars().0.borrow_mut().take();
        }
        // VoiceOver is moved to the control the focus came to, which is this
        // view when the view is the element of the field.
        let focus: Option<&AnyObject> = match &focused {
            Some(element) if keyboard.is_some() => Some(self),
            Some(element) => Some(element),
            None => None,
        };
        let key = controls.iter().position(|control| control.focused).map(|i| frames.reader_key(i).into_owned());
        let moved = focused.is_some() && shared.focused != key;
        shared.focused = key;
        shared.elements = children;
        let children: Vec<&AnyObject> = shared.elements.iter().enumerate().map(|(at, (_, _, element))| -> &AnyObject {
            if Some(at) == keyboard { self } else { element }
        })
        .collect();
        // SAFETY: every element was made for this view, and the argument of a
        // notification is one of them, the view, or none.
        unsafe {
            holder.setAccessibilityElements(Some(&NSArray::from_slice(&children)), holder.mtm());
            if moved && let Some(focus) = focus {
                UIAccessibilityPostNotification(UIAccessibilityScreenChangedNotification, Some(focus));
            } else if changed {
                UIAccessibilityPostNotification(UIAccessibilityLayoutChangedNotification, None);
            }
        }
    }

    /// Puts one thing a person did on the list the next frame is given.
    fn push(&self, input: Input) {
        self.ivars().borrow_mut().input.push(input);
        wake(&self.ivars());
    }

    /// Keep the same delegate for both calls. A delegate can ask about the
    /// field inside either call, so never hold a borrow of Shared across it.
    fn updates(&self) -> impl FnMut(Update) + '_ {
        let delegate = self.ivars().borrow().delegate.load();
        let view = ProtocolObject::from_ref(self);
        move |update| match update {
            Update::Will { text, selection } => {
                if let Some(delegate) = &delegate {
                    if text { delegate.textWillChange(Some(view)); }
                    if selection { delegate.selectionWillChange(Some(view)); }
                }
            }
            Update::Did { text, selection, field } => {
                self.ivars().borrow_mut().field = field;
                if let Some(delegate) = &delegate {
                    if selection { delegate.selectionDidChange(Some(view)); }
                    if text { delegate.textDidChange(Some(view)); }
                }
            }
        }
    }

    /// Do not overtake a queued tap or key that may change focus. Keep the
    /// shared state free while the program receives the change callback.
    fn edit(&self, input: Input) {
        let state = self.ivars().borrow().drawer.upgrade();
        if let Some(state) = state
            && let Ok(mut app) = state.try_borrow_mut()
            && app.size.2 > 0.0
        {
            let pending = self.ivars().borrow_mut().take_pending(app.size);
            match app.screen.edit(&input, &pending, self.updates()) {
                Some(Ok(field)) => self.ivars().borrow_mut().field = field,
                Some(Err(error)) => eprintln!("inuit: {error}"),
                None => {
                    let mut shared = self.ivars().borrow_mut();
                    shared.input = pending.input;
                    shared.data_pending = pending.data;
                    shared.input.push(input);
                }
            }
            drop(app);
            wake(self.ivars());
        } else {
            self.push(input);
        }
    }

    /// The field as the screen reported it after the last edit or frame.
    fn field(&self) -> Option<Field> {
        self.ivars().borrow().field.clone()
    }

    /// How much text the field that has the focus holds, in UTF-16 units.
    fn length(&self) -> usize {
        self.field().map_or(0, |field| field.text.encode_utf16().count())
    }

    /// A place in the text at `at` UTF-16 units.
    fn place(&self, at: usize) -> Retained<Place> {
        let allocated = Place::alloc(self.mtm()).set_ivars(at);
        // SAFETY: this is the main thread and the signature is that of NSObject's initializer.
        let place: Retained<Place> = unsafe { msg_send![super(allocated), init] };
        place
    }

    /// The same place, as the position object the keyboard takes.
    fn position(&self, at: usize) -> Retained<UITextPosition> {
        self.place(at).into_super()
    }

    /// A range of the text between two places.
    fn span(&self, start: usize, end: usize) -> Retained<UITextRange> {
        let allocated = Span::alloc(self.mtm()).set_ivars((self.place(start), self.place(end)));
        // SAFETY: this is the main thread and the signature is that of NSObject's initializer.
        let span: Retained<Span> = unsafe { msg_send![super(allocated), init] };
        span.into_super()
    }

    /// The place `offset` UTF-16 units from a position, or none when that is
    /// outside the text the view answers with.
    fn shifted(&self, position: &UITextPosition, offset: NSInteger) -> Option<Retained<UITextPosition>> {
        let from = at(position);
        let to = from as isize + offset as isize;
        if to < 0 || to > self.length() as isize {
            return None;
        }
        Some(self.position(to as usize))
    }

    /// The keys of one key event that Inuit reads itself: a key that gives no
    /// text, Command-A and Command-V. Returns false when a key is left to the
    /// system's text input.
    fn keys(&self, event: &UIPressesEvent) -> bool {
        let mut read = true;
        for press in event.allPresses().iter() {
            match press.key(self.mtm()).as_deref().and_then(|key| self.key(key)) {
                Some(input) => self.push(input),
                None => read = false,
            }
        }
        read
    }

    /// What a key of a hardware keyboard means to the screen, when Inuit reads
    /// it itself.
    fn key(&self, key: &UIKey) -> Option<Input> {
        let flags = key.modifierFlags();
        let command = flags.contains(UIKeyModifierFlags::Command);
        let extend = flags.contains(UIKeyModifierFlags::Shift);
        Some(match key.keyCode() {
            UIKeyboardHIDUsage::KeyboardDeleteOrBackspace => Input::Key(Key::Backspace),
            UIKeyboardHIDUsage::KeyboardDeleteForward => Input::Key(Key::Delete),
            // An arrow moves by a character, or to an end of the text with
            // Command, and Shift keeps the anchor so that the selection grows.
            UIKeyboardHIDUsage::KeyboardLeftArrow => Input::Key(Key::Move { to: if command { Move::Start } else { Move::Backward }, extend }),
            UIKeyboardHIDUsage::KeyboardRightArrow => Input::Key(Key::Move { to: if command { Move::End } else { Move::Forward }, extend }),
            UIKeyboardHIDUsage::KeyboardUpArrow => Input::Key(Key::Up),
            UIKeyboardHIDUsage::KeyboardDownArrow => Input::Key(Key::Down),
            UIKeyboardHIDUsage::KeyboardReturn | UIKeyboardHIDUsage::KeypadEnter => Input::Key(Key::Enter),
            UIKeyboardHIDUsage::KeyboardEscape => Input::Key(Key::Escape),
            UIKeyboardHIDUsage::KeyboardTab => Input::Key(Key::Tab),
            UIKeyboardHIDUsage::KeyboardA if command => Input::Key(Key::SelectAll),
            UIKeyboardHIDUsage::KeyboardV if command => {
                // SAFETY: the type is a static string UIKit defines.
                return unsafe { UIPasteboard::generalPasteboard().string() }.map(|text| Input::Pasted(text.to_string()));
            }
            _ => return None,
        })
    }
}

/// The place a position names. The keyboard hands back the positions the view
/// made, and at times none at all or one of its own, so any other position is
/// the start of the text the view answers with.
fn at(position: &UITextPosition) -> usize {
    let pointer = core::ptr::from_ref(position);
    if pointer.is_null() {
        return 0;
    }
    position.downcast_ref::<Place>().map_or(0, |place| *place.ivars())
}

/// The start and the end of a range, with the same rule for a range the view did
/// not make.
fn bounds(range: &UITextRange) -> (usize, usize) {
    let pointer = core::ptr::from_ref(range);
    if pointer.is_null() {
        return (0, 0);
    }
    range.downcast_ref::<Span>().map_or((0, 0), |span| {
        let (start, end) = span.ivars();
        (at(start.as_ref()), at(end.as_ref()))
    })
}

/// What the view keeps to draw the next frame.
struct App {
    view: Retained<InuitView>,
    /// A plain view around the drawing view, with the same frame in the view
    /// of the program. It holds the elements a screen reader reads: UIKit
    /// takes the drawing view, which is a text input, for an element of its
    /// own, and an element holds no elements.
    holder: Retained<UIView>,
    /// The layer Metal draws into. Its pixels are blue, green, red and an
    /// unused byte, the same as a picture of the processor's painter.
    layer: Retained<CAMetalLayer>,
    renderer: inuit_gpu::Renderer,
    screen: Screen,
    /// The size of the view in points and the scale of its screen, as they
    /// were at the last frame.
    size: (f32, f32, f32),
    /// What came in through the view since the last frame: touches, typed text,
    /// keys and the compositions of an input method.
    shared: Rc<RefCell<Shared>>,
    /// The commands of the last frame, which may still be running.
    last: Option<Retained<ProtocolObject<dyn MTLCommandBuffer>>>,
    /// Calls the view once for each frame of the display while the screen has
    /// something to draw. It is paused when nothing has to be drawn, so that a
    /// screen that shows nothing new costs no wake-ups.
    link: Retained<CADisplayLink>,
}

/// A screen shown in a view of a program on iOS or Mac Catalyst. Dropping it
/// also detaches it.
pub struct Attached {
    state: Rc<RefCell<App>>,
    /// What wakes the screen. It is held here, so that waking takes no borrow
    /// of the state: a program may give the screen data from inside an event,
    /// while a frame holds that state.
    shared: Rc<RefCell<Shared>>,
    /// The view that was added to the view of the program. It holds the view
    /// that draws, and the elements a screen reader reads.
    holder: Retained<UIView>,
    /// The display link of the screen, to end it when the screen is detached:
    /// a program may detach from inside an event, while a frame is drawn and
    /// the state is borrowed.
    link: Retained<CADisplayLink>,
}

/// Adds a Metal view to a view of the program, over `frame`, in the coordinates
/// of that view and in points. It must be done on the main thread.
///
/// The view keeps the `frames` object until it is detached.
pub fn attach(parent: &UIView, frame: CGRect, frames: Box<dyn Frames>) -> Result<Attached, String> {
    attach_screen(parent, frame, Screen::Other(frames))
}

pub(crate) fn attach_screen(parent: &UIView, frame: CGRect, screen: Screen) -> Result<Attached, String> {
    let state = App::new(parent.mtm(), frame, screen)?;
    let (holder, shared, link) = {
        let state = state.borrow();
        (state.holder.clone(), Rc::clone(&state.shared), state.link.clone())
    };
    parent.addSubview(&holder);
    // The first frame is drawn as soon as the view is in a window.
    wake(&shared);
    Ok(Attached { state, shared, holder, link })
}

impl Attached {
    /// Says that the screen has to be drawn again. A program calls it after it
    /// has given the screen new data.
    pub fn wake(&self) {
        self.shared.borrow_mut().data_pending = true;
        wake(&self.shared);
    }

    /// Moves the view to another rectangle of its parent, in points. The screen
    /// is laid out again at the new size by the next draw.
    pub fn set_frame(&self, frame: CGRect) {
        self.holder.setFrame(frame);
        wake(&self.shared);
    }

    /// Draws the screen if something changed since the last draw, and says
    /// whether it did.
    pub fn draw(&self) -> bool {
        draw(&self.state)
    }

    /// Removes the view of the screen from its parent and ends the screen.
    pub fn detach(self) {
        drop(self);
    }
}

impl Drop for Attached {
    fn drop(&mut self) {
        self.link.invalidate();
        self.holder.removeFromSuperview();
    }
}

impl App {
    /// Makes the view over `frame` and what draws into it.
    fn new(main: MainThreadMarker, frame: CGRect, screen: Screen) -> Result<Rc<RefCell<Self>>, String> {
        let renderer = inuit_gpu::Renderer::new()?;
        let shared: Rc<RefCell<Shared>> = Rc::new(RefCell::new(Shared { dirty: true, ..Shared::default() }));
        let holder = UIView::initWithFrame(UIView::alloc(main), frame);
        let allocated = InuitView::alloc(main).set_ivars(Rc::clone(&shared));
        // SAFETY: the rectangle is finite, this is the main thread, and the
        // signature is that of NSView's initializer.
        let view: Retained<InuitView> = unsafe { msg_send![super(allocated), initWithFrame: CGRect { origin: CGPoint { x: 0.0, y: 0.0 }, size: frame.size }] };
        holder.addSubview(&view);
        // The drawing view follows the view around it when that is moved or given another size.
        view.setAutoresizingMask(UIViewAutoresizing::FlexibleWidth | UIViewAutoresizing::FlexibleHeight);
        // The layer of the view is of the class the view names, which is the
        // layer Metal draws into.
        let layer: Retained<CAMetalLayer> = view.layer().downcast().map_err(|_| "the layer of the view is not a Metal layer".to_string())?;
        layer.setDevice(Some(renderer.device()));
        layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
        let link = unsafe {
            // SAFETY: the view answers the selector, and the link keeps the
            // view alive only until it is invalidated.
            let link = CADisplayLink::displayLinkWithTarget_selector(&view, sel!(inuitDisplayLink:));
            link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes);
            link
        };
        link.setPaused(true);
        // Let UIKit separate direct touches from pointer drags. Only the
        // pointer recognizer also accepts wheel and trackpad scroll events.
        // The recognizer still identifies the source after the last touch lifts.
        for (types, mask) in [
            (&[UITouchType::Direct][..], UIScrollTypeMask::empty()),
            (&[UITouchType::IndirectPointer, UITouchType::Indirect, UITouchType::Pencil][..], UIScrollTypeMask::All),
        ] {
            let drag = unsafe { UIPanGestureRecognizer::initWithTarget_action(UIPanGestureRecognizer::alloc(view.mtm()), Some(&*view), Some(sel!(inuitPan:))) };
            let types: Vec<_> = types.iter().map(|kind| NSNumber::new_isize(kind.0)).collect();
            drag.setAllowedTouchTypes(&NSArray::from_retained_slice(&types));
            drag.setAllowedScrollTypesMask(mask);
            view.addGestureRecognizer(&drag);
        }
        let state = Rc::new(RefCell::new(Self {
            view,
            holder,
            layer,
            renderer,
            screen,
            size: (0.0, 0.0, 0.0),
            shared: Rc::clone(&shared),
            last: None,
            link,
        }));
        shared.borrow_mut().drawer = Rc::downgrade(&state);
        Ok(state)
    }
}

/// Says that the screen has to be drawn again, and wakes the display link when
/// it is asleep and nothing else is drawing.
fn wake(shared: &Rc<RefCell<Shared>>) {
    shared.borrow_mut().dirty = true;
    let Some(state) = shared.borrow().drawer.upgrade() else { return };
    if let Ok(app) = state.try_borrow_mut() {
        if app.link.isPaused() {
            app.link.setPaused(false);
        }
    }
}

/// Looks for a reason to draw the screen, and draws it into a drawable. The
/// display link sleeps again when nothing is left to draw. Returns whether it
/// drew.
fn draw(state: &Rc<RefCell<App>>) -> bool {
    let Ok(mut guard) = state.try_borrow_mut() else { return false };
    let app = &mut *guard;
    let bounds = app.view.bounds();
    let (width, height) = (bounds.size.width as f32, bounds.size.height as f32);
    let native = app.view.display_scale();
    if app.view.contentScaleFactor() != native {
        app.view.setContentScaleFactor(native);
    }
    if app.layer.contentsScale() != native {
        app.layer.setContentsScale(native);
    }
    let scale = native as f32;
    let (pixels_w, pixels_h) = ((width * scale).round() as u32, (height * scale).round() as u32);
    if pixels_w == 0 || pixels_h == 0 {
        // Nothing can be drawn into a view with no pixels. The display link
        // sleeps until the view has a size, and a new frame or layout wakes it.
        app.link.setPaused(true);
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
        wake(&app.shared);
    }
    // A touch or a key is answered on a screen that was just made.
    let dirty = app.shared.borrow().dirty || app.screen.frames().needs_frame();
    if !dirty && app.shared.borrow().input.is_empty() {
        return false;
    }
    app.shared.borrow_mut().dirty = false;
    let Some(drawable) = app.layer.nextDrawable() else {
        // Every drawable is still on the screen. The next frame draws.
        wake(&app.shared);
        return false;
    };
    let mut failure = None;
    let mut commands = None;
    let pending = app.shared.borrow_mut().take_pending(app.size);
    let drawn = app.screen.frame(&pending, &mut |source| {
        match app.renderer.present(&source, &drawable.texture(), drawable.as_ref(), pixels_w, pixels_h) {
            Ok(shown) => commands = Some(shown),
            Err(error) => failure = Some(error),
        }
    }, app.view.updates());
    let frames = app.screen.frames();
    // The commands may still be running when the next frame is made.
    app.last = commands;
    if let Some(error) = failure.or(drawn.err()) {
        // The screen belongs to the program, which goes on showing it.
        eprintln!("inuit: {error}");
    } else {
        // The controls are those of the frame that was just drawn.
        app.view.publish_controls(frames);
    }
    // The caret is told to the view in points of the view, where the keyboard
    // places the candidates of an input method.
    app.shared.borrow_mut().caret = frames.caret_rect().map(|(x, y, w, h)| {
        CGRect { origin: CGPoint { x: (x / scale) as f64, y: (y / scale) as f64 }, size: CGSize { width: (w / scale) as f64, height: (h / scale) as f64 } }
    });
    // A program may have queued new data from inside the event callback.
    if frames.needs_frame() {
        wake(&app.shared);
    }
    // A fling goes on until it slows down or a new touch begins.
    app.shared.borrow_mut().flown();
    // The display link sleeps until something changes.
    if !app.shared.borrow().dirty {
        app.link.setPaused(true);
    }
    true
}
