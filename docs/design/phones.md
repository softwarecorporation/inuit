# Inuit on the phones

The fourth milestone of Inuit is to reach phones: the same screen on iOS and
Android, drawn by Inuit, with the font service of each platform beside Inuit's
own. This document describes what a program on a phone calls, how it gives Inuit
a place to draw in, how it gives a screen and its data, how it receives events,
how fonts are found, how the libraries are built and linked, and what was
checked.

Two crates hold the work. Each exposes a plain C interface, in the style of
[`abi.md`](abi.md), so a program written in Swift, Objective-C, Objective-C++ or
Kotlin calls it without Rust, and a program in any other language calls the same
functions through the library of Inauguration.

| Crate | Where it draws | Header |
| --- | --- | --- |
| `inuit-ios` | In a view of a UIKit program, on iOS and Mac Catalyst, with Metal | `crates/inuit-ios/include/inuit_ios.h` |
| `inuit-android` | On the surface of an Android program, with Vulkan | `crates/inuit-android/include/inuit_android.h` |

Both take the screen from `inuit::ScreenFrames`, which keeps the data and the
fields of a screen and reports its events. It is built for every target, so a
screen behaves the same on a desktop and on a phone.

## What a program calls

### iOS and Mac Catalyst

```c
typedef struct { float x, y, width, height; } inuit_rect;
typedef struct inuit_view inuit_view;
typedef void (*inuit_event_fn)(void *user, const uint8_t *line, size_t length);

inuit_view *inuit_ios_attach(void *parent, inuit_rect frame,
                             const uint8_t *source, size_t source_length,
                             const inuit_fonts *fonts,
                             inuit_event_fn event, void *user,
                             char *error, size_t error_capacity);
void inuit_ios_set_frame(inuit_view *view, inuit_rect frame);
int inuit_ios_set_data(inuit_view *view, const uint8_t *data, size_t length);
void inuit_ios_detach(inuit_view *view);
```

Every function is called on the main thread. `inuit_ios_attach` returns `NULL`
when the screen or a font could not be read, and writes the reason to `error`.
The header says what each parameter is.

### Android

```c
inuit_view *inuit_android_attach(ANativeWindow *window, float scale,
                                 const uint8_t *source, size_t source_length,
                                 const inuit_fonts *fonts,
                                 inuit_event_fn event, void *user,
                                 char *error, size_t error_capacity);
void inuit_android_set_frame(inuit_view *view, uint32_t width, uint32_t height);
int inuit_android_set_data(inuit_view *view, const uint8_t *data, size_t length);
int inuit_android_frame(inuit_view *view);
void inuit_android_tap(inuit_view *view, float x, float y);
void inuit_android_scroll(inuit_view *view, float x, float y, float dx, float dy);
void inuit_android_text(inuit_view *view, const uint8_t *text, size_t length);
void inuit_android_composing(inuit_view *view, const uint8_t *text, size_t length, int32_t cursor);
void inuit_android_unmark(inuit_view *view);
void inuit_android_key(inuit_view *view, int32_t key);
int inuit_android_selection(inuit_view *view, int32_t selection[2], int32_t composing[2]);
int inuit_android_caret(inuit_view *view, float rect[4]);
void inuit_android_detach(inuit_view *view);
```

A program in Kotlin calls none of these directly. It adds one Kotlin class to
its module, `InuitView`, which is a `SurfaceView` that calls them through JNI
and gives each event back as a string of Java. The class is kept at
`examples/phone/android/app/src/main/java/software/corporation/inuit/InuitView.kt`:

```kotlin
val screen = InuitView(context)
screen.setOnEvent { line -> /* one JSON object on one line */ }
screen.show(source, sans, bold, mono)   // the .inui file and three font files
screen.setData(json)
```

The functions after `inuit_android_set_data` in the list above are what
`InuitView` forwards: a touch, a drag, the text the keyboard commits, the text
an input method is composing, a key that gives no text, and the questions the
input method asks about the caret and the selection.

`inuit_android_frame` draws the screen when something changed since the last
one, and hands the surface the picture of a frame that was drawn. It returns 1
when it drew. It returns 0 when nothing changed, and also when the graphics
processor still has a frame or the surface gave no image at that moment: the
screen is drawn again on a later call. Nothing waits for the processor, so
the main thread of the program answers the system while a picture is drawn.

A program in C has no way to ask whether a picture is still on its way, so it
calls the function on each frame of the display while the screen is shown. The
call does nothing when nothing is to be done. `InuitView` asks through its own
layer and calls only while a picture is on its way or the screen has changed.

The surface of a view goes away when its window is hidden. A worker started at
attachment waits for Vulkan and releases that surface. Replacing a screen on
the same live window instead releases the presenter before its successor
claims the window. Each swapchain image has its own presentation semaphore.
When the window returns, `InuitView` gives the same screen to the new surface,
so the screen keeps its data, the text of its fields and their focus. When the
view leaves its window for good, as when its activity is made again as the
phone turns, the screen ends with it: the program shows the screen again and
gives the data again, and the text of the fields is lost. A program in C has
`inuit_android_detach` and `inuit_android_attach`, which end the screen and make
a new one, and gives the data again.

## The place to draw in, and its size

**On iOS** the program gives Inuit one of its views, a `UIView`. Inuit makes a
view of its own, adds it to that view over `frame` and draws into it with Metal:
the layer of the new view is the Metal layer. No window is made, and no view
library and no graphics library sits between Inuit and UIKit and Metal. The
rectangle is in points. A Metal-backed view can start at 1× on a 2× screen.
Inuit takes the native scale from the screen of the current window, sets it on
the view and layer and multiplies the point size by it to size the drawable in
pixels. Taps and drags use the same scale. `inuit_ios_set_frame` moves the
screen when the layout changes.

**On Android** the program gives Inuit a surface, an `ANativeWindow` that
`ANativeWindow_fromSurface` makes from the surface of a `SurfaceView`. Android
has no layer for a graphics processor to draw into directly, so Inuit makes a
Vulkan swapchain on the surface. The same compute shader as the offscreen Vulkan
backend draws the records into a storage buffer, and a copy puts the pixels into
an image of the swapchain, which is then handed to the surface. The size comes
from the surface in pixels. The program gives the scale, the density of the
display, when it attaches, and `inuit_android_set_frame` says that the surface
has a new size; the swapchain is then made again for it.

A pixel of the picture is blue, green, red and an unused byte, as the painter of
the processor writes it. A surface that takes a pixel in that order has its
swapchain made with that format. A surface that takes only red, green, blue and
alpha in that order, as the emulator of Android does, has the two bytes of a
pixel exchanged on the processor between the drawing and the copy.

## The screen, its data and events

- **The screen** is given once, when the program attaches. It is the bytes of an
  `.inui` file, which Inuit lowers on the phone, or View IR as JSON, which Inuit
  reads as it is.
- **The data** is one JSON object, given through `set_data`. The bytes are
  compared with the ones given before. The function returns 1 and nothing is laid
  out again when they are the same, 0 when the screen is drawn again, and -1 when
  the bytes are not a JSON object, in which case the old data stays. The screen
  has no data until the program gives it some.
- **Each event** calls the callback once, on the main thread, with one JSON
  object on one line and no newline at the end. The line is valid only until the
  callback returns. The lines are the same as those the headless command prints:
  - a tap on a node that reports an event:
    `{"event":"choose:1","key":"items[1]","path":"...","type":"event"}`
  - a tap that hit no such node: `{"hit":false,"key":null,"type":"tap"}`
  - a change in the text of a field that has the focus:
    `{"change":"files","id":"...","key":"#3","path":"screen/#3","type":"change"}`
  - a key that gives no text of its own, such as enter, escape, tab, up and
    down: `{"key":"enter","type":"key"}`

**Scrolling.** A box of a screen that can scroll scrolls the same way on both
phones, and as it does when a wheel turns on a Mac: the box under the point
moves by the distance given, and it stops at its ends. A drag up the screen
shows what lies below. A finger is given to the screen as `Input::FingerScroll`
and a pointer as `Input::Scroll`: a finger leaves no row hovered where it
passed, and a press it began ends without a tap.

- On Android the program calls `inuit_android_scroll` for each movement of a
  drag, and then on each frame of a fling. `InuitView` does this. A touch counts
  as a drag once it moved further than the system lets a finger waver, and is
  then no tap. When the finger leaves with speed, the view continues the scroll
  with the fling of the system until the fling ends, and stops it at once when
  a new touch begins. Each movement is given as `Input::FingerScroll`.
- On iOS the view receives the touches itself, so the program calls nothing.
  UIKit tells a touch of a finger from a pointer, so the view has a gesture
  recognizer for each. A drag of a finger, and the fling that follows it, give
  `Input::FingerScroll`. A drag of a mouse and the wheel or trackpad of a Mac
  give `Input::Scroll`. A drag that ends with speed goes on as a fling until it
  slows down or a new touch begins. A touch that moved is no tap.

**The keyboard.** Whoever draws a screen keeps the state of its fields. The
view of Inuit keeps no text of its own: it hands whatever the system gives it to
the screen as one `Input`, in the words of `inuit-window`, and it answers the
keyboard's questions with what the screen reported about the focused field after
the last frame.

- On iOS the view is a text input of UIKit. It receives touches and keys
  itself, and passes keys through the system's text input, so an input method
  that composes text works in it. The program forwards nothing. A screen that
  opens with a field focused shows its caret and raises no keyboard. The
  keyboard comes up when a tap lands on the view while a field has the focus,
  and goes away when the field loses it. On a Mac, where the app runs as Mac
  Catalyst, the view takes the keyboard as soon as a field has the focus,
  because a Mac has no software keyboard. UIKit keeps Tab for moving between its
  controls and does not hand it to a view that only reads presses, so the view
  claims Tab as a key command. When the keyboard corrects a word, it names a
  range of the text of the field and gives the text that replaces it. The view
  gives the screen `Input::Replace`, with the range in UTF-16 units from the
  start of the field, as UIKit counts it, and the caret stands after the new
  text. Once the screen has drawn, UIKit can read the new text, selection and
  marked range as soon as an edit returns. The screen applies earlier keys and
  program data first, without waiting for a Metal drawable. For a change from
  outside the keyboard, the view notifies the text input delegate before the
  frame and again after the new field is available. Drawing the keyboard's own
  edit does not send those notifications.
- On Android a view must be written in Kotlin, so `InuitView` is the text input.
  Its `InputConnection` commits text and composing text to Inuit, and after each
  frame it tells the input method where the caret and the selection are. The
  keyboard comes up by the same rule as on iOS. A key of a hardware keyboard
  goes to the input method first; a key the input method leaves is read by the
  view, which commits its character when it is released or forwards it as a key
  when it is pressed. A keyboard that corrects a word reaches the field the
  same way: `InuitView` takes `replaceText`, which Android has from API level
  34, and on an older system a composing region followed by the text that is
  committed. The screen is given `Input::Replace`, with the range
  in UTF-16 units from the start of the field, whatever the field has selected.
  For a replacement, a commit or a composition, Android counts a positive
  cursor position from the end of the new text (1 is the end), and zero or a
  negative position from its start. Later edits wait for that move. Surrounding
  deletion counts UTF-16 units or Unicode code points as requested, skipping
  the selection and the marked text. It never removes half a surrogate pair.

## What a screen reader reads

VoiceOver and TalkBack read the controls of a screen through its view. After
each frame the screen gives its controls through `Frames::accessibility()` of
`inuit-window`: one for every button, input, named image and text of the last
drawing, with its path, its role, its name, its rectangle in points, whether it
has the focus, whether it is disabled or pressed, and the text of an input. A
new frame replaces them and their actions. The view on macOS answers the
accessibility of AppKit with the same controls.

On Android, TalkBack gets one read-only `ProgressBar` for a progress bar.
Its name includes the caption unless `aria-label` replaces it. The view
reports the range from zero to `max` and the current value within it.
If Android cannot represent the range or would round a partial bar to empty
or full, the view reports the fraction from zero to one instead.
It also reports the amount and maximum in their original units, with up to
15 significant digits. Android 11 and later get this as the state description.
Earlier versions get it after the caption.

Android also omits the first text child directly after a group with
`role="progressbar"` at the path `/#0` relative to the group. For an
authored `div` with that role, this can hide text the host and guest ABI
keep. Those readers omit only a built-in progress bar's generated caption.

A text inside a button or an input is not listed: the name of the control joins
the text inside it, and an element of its own would take the touch from the
control, where pressing it would do nothing. Outside a loop a control keeps its
element by path and name, except that inline links use opaque reader keys.
Two paragraphs with the same explicit `id` can expose the same link path.
Use the reader key to find the right paragraph and anchor. If the path,
spoken name and event become ambiguous, the old keys retire. A width change
that hides one of two identical links also retires both keys. Look up the
remaining link by its new key, even when the application data is unchanged.
Inside `forEach`, a path names a position. The phone
instead keeps an opaque reader key for the same template control, name and
action in the same item. Each enclosing list must identify its item by a unique
`id`, or `key` if there is no usable `id` (nonempty string or integer, with
types kept distinct). Through `iter()` and `enumerate()` the [reader follows
the original row](../../crates/inuit/tests/accessibility.rs), even when its
position changes. The application must not reuse a key for a different item.
Missing or duplicate keys keep their elements on unchanged redraws only.
When the data changes, those elements retire. An action queued before the
update checks its reader key against the new frame, so a moved row reports
its current path and a retired action does nothing.

Keyboard focus on a loop button or inline link follows the same identity.
Enter and Space use the new path even if the press was queued before the
update. Removing the item clears the ring instead of pressing its replacement.

`ScreenFrames` keeps the numbers privately. Wrappers that forward
`Frames::accessibility` should also forward `Frames::reader_key` with the same
slice index. Its default uses the path. A direct text edit preserves list order
and events. Unless the edit changes a bound `id` or `key`, the host rechecks
only invalidated names and retires ambiguous actions without rebuilding keys.

Both views use the names the screen supplies, including the alternative text
of an image and the label linked to a field. A linked label is read with the
field even when another control stands between them. A field without a label
can take its name from its placeholder. A disabled box disables its controls
for the screen reader too: they are read but cannot be activated.
When a field disappears or a box around it becomes disabled, the next
successful frame ends editing and drops marked text without committing it.
The user must focus the field again after it returns or becomes enabled.

- **On iOS** a plain view around the view that draws is an accessibility
  container of UIKit with one element for each control. UIKit takes the view
  that draws, which is a text input, for an element of its own, and an element
  holds no elements. Buttons, images, links, headings, search fields and static
  text carry their UIKit traits. VoiceOver reads a switch as on or off and a
  checkbox as checked or unchecked. The form name is a fallback for a missing
  name. The label includes the field type, whether it is required and whether
  its value is invalid, even when hints are off. The hint gives the minimum,
  maximum and step when supplied. A field reports its live value, never a
  template default or a password. A disabled control is not
  enabled, which VoiceOver reads as dimmed. The field that has the keyboard is
  read through the view that draws, which is the first responder: a test of
  the interface of the system finds the keyboard only in an element that is in
  the tree, and no element made for the field takes the typing. For as long as
  the field has the keyboard, that view stands in the list at the place of the
  field, with its name, its text and its rectangle, and it says that it is
  focused. Pressing an element starts the frame in which the screen presses the
  control, and an input that is pressed takes the keyboard, as it does after a
  tap. VoiceOver is told that the layout changed
  when a control appears or goes away, and it is told to move to a control that
  the focus comes to. It is told nothing after a frame that changed neither.
- **On Android** the view has one virtual child for each control, which keeps
  its number while the screen draws a control with the same reader key and
  name. Android reads a named image as an image, a button as a button and an
  input as an edit box with its value. A more specific role can identify a
  switch, a checkbox or a number picker. The view reports invalid fields and,
  from Android 11, marks required fields in their state description.
  The active picker option or tab reports `Selected` in its state description
  on Android 11 and newer. Earlier versions append it to the spoken name.
  In touch exploration the finger hovers over a child to hear it, and a double
  tap presses the child that has the accessibility focus. Pressing activates
  the control of the last drawing with the child's reader key; a control that is
  gone or disabled is not activated. The screen reader is told when the
  controls change, and nothing is sent while no screen reader runs. The Kotlin
  view reaches the controls through two functions of its own layer, which are
  not in the header: one returns the controls of the last drawing as JSON, and
  one activates the control by `readerKey`. The public `path` is unchanged.

## How fonts are found

A program gives the screen up to three font files in an `inuit_fonts`: the sans
font that every text is drawn with unless it names another, a bold file for the
heavier weights when the sans font is not variable, and a monospace font. Each
file is read by Inuit's own font service, `inuit-text`, and Inuit makes the
glyph masks itself. A variable font supplies multiple weights from one file.

When the program gives no fonts, Inuit takes the font of the phone.

- **On iOS** Inuit asks CoreText, the font service of the system, for the file of
  the system font and reads that file. The outlines of the system font do not
  open in Inuit's reader, so Inuit then takes the first font file of the system
  whose outlines it can read, which is Helvetica.
- **On Android** Inuit reads the files that the system draws its default text
  with: Roboto Regular, Roboto Bold and Droid Sans Mono, which are under
  `/system/fonts`.

A character that the fonts of a screen lack, such as a Chinese character in a
screen drawn in Geist, is drawn from a font of the system that has it, when the
phone has one. Inuit reads that font itself and still makes the glyph masks
itself.

- **On iOS** the fonts are the ones CoreText names: Helvetica, then the fonts
  for Chinese, Japanese and Korean of the system.
- **On Android** the fonts are under `/system/fonts`: the collection of Noto
  for Chinese, Japanese and Korean, with its face for Simplified Chinese
  first, then `NotoColorEmoji.ttf` for colour emoji and the fonts of Noto for
  Arabic, Devanagari, Hebrew, Bengali, Thai, Armenian and Ethiopic. A file that
  a phone does not have is skipped.

## Building the libraries

### iOS and Mac Catalyst

```sh
sh scripts/inuit-apple.sh [folder]
```

The script builds `inuit-ios` as one static library for five targets and packs
them into one XCFramework with three slices, with the header. The folder
receives `Inuit.xcframework`, in `target` by default.

| Target | Where it runs | Slice of the XCFramework |
| --- | --- | --- |
| `aarch64-apple-ios` | An iPhone or an iPad | `ios-arm64` |
| `aarch64-apple-ios-sim`, `x86_64-apple-ios` | A simulator on an Apple silicon or an Intel Mac | `ios-arm64_x86_64-simulator` |
| `aarch64-apple-ios-macabi`, `x86_64-apple-ios-macabi` | Mac Catalyst, on Apple silicon and on Intel | `ios-arm64_x86_64-maccatalyst` |

The toolchain must have the five targets installed:

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim x86_64-apple-ios aarch64-apple-ios-macabi x86_64-apple-ios-macabi
```

Each build goes through `scripts/build-slot.sh`. The packaging script uses
`IPHONEOS_DEPLOYMENT_TARGET` (17.0 by default) for both the tools and the
build directory. For example, `17`, `000017.0` and `17.0000` all build as
`17.0` under `target/apple/17.0`. A lower minimum gets its own directory so
it cannot reuse newer objects or shaders. The XCFramework still goes to the
requested folder. The build requests Metal 3.0 and names the device,
Simulator or Mac Catalyst target explicitly. This lets a package for iOS
16.2 include a shader for 16.2. Metal 3.1 would raise its minimum to 17.0.

An Xcode project uses the XCFramework like this:

- Add `Inuit.xcframework` to the target, in the phase that links frameworks, and
  do not embed it. Xcode picks the slice for the platform it builds for and
  copies the header beside the built products.
- Include the header in the bridging header of the target:
  `#include "inuit_ios.h"`.
- Link the frameworks that the library calls, which the header names:

```
OTHER_LDFLAGS = $(inherited) -framework Metal -framework QuartzCore -framework CoreText
```

The host app under `examples/phone/ios` does exactly this.

With the framework in `target`, run the two accessibility audits on an iPhone
simulator. Use its identifier from `xcrun simctl list devices available`:

```sh
xcodebuild test -jobs 2 -project examples/phone/ios/InuitHost.xcodeproj \
  -scheme InuitHost -destination "platform=iOS Simulator,id=$UDID" \
  -parallel-testing-enabled NO
```

Each test selects one screen, checks that its title, actions and field labels
appear once in the accessibility tree, then calls `performAccessibilityAudit()`.
The test result keeps a screenshot of each screen.

### Android

```sh
sh scripts/inuit-android.sh [folder]
```

The script builds `inuit-android` as `libinuit_android.so` for `arm64-v8a`,
`armeabi-v7a` and `x86_64` with the linkers of the Android NDK. By default the
folder is `target/inuit-android`. The toolchain must have the three targets
installed:

```sh
rustup target add aarch64-linux-android armv7-linux-androideabi x86_64-linux-android
```

The NDK is found in the Android SDK; set `ANDROID_NDK` to its root when it is
elsewhere. An Android project puts the folder of the script into `jniLibs` and
adds `InuitView.kt` to its module. The example host uses the default folder
and has no Gradle wrapper. Build it with Gradle 8.10 and JDK 17. If any ABI
fails to rebuild, stop. Gradle can still package an old library from that folder.

```sh
sh scripts/inuit-android.sh &&
gradle -p examples/phone/android :app:assembleDebug
```

The script links `arm64-v8a` and `x86_64` for 16 KiB pages. Check the APK's
uncompressed library offsets with `zipalign` from Android Build Tools 35 or
later. Separately, use the NDK's `llvm-readelf` on each extracted library.
Every ELF `LOAD` segment must have `Align` of at least `0x4000` on these two
ABIs. The archive check alone cannot tell you that.

```sh
apk=examples/phone/android/app/build/outputs/apk/debug/app-debug.apk
zipalign -c -P 16 -v 4 "$apk"
for abi in arm64-v8a x86_64; do
    echo "$abi"
    unzip -p "$apk" "lib/$abi/libinuit_android.so" | llvm-readelf -lW -
done
```

## What was checked, and what was not

- **iOS, through Mac Catalyst.** No simulator could start on the Mac of
  2026-12-21, so the host app under `examples/phone/ios` was built for Mac
  Catalyst and run there. The host drew `.inui` files in Geist. A click on a
  row, keystrokes in two fields and Tab reached the host as event lines.
  A list with 24 rows, which is longer than the
  window, was scrolled by a drag of the mouse, which went on as a fling, and
  by the wheel of the mouse in both directions.
- **iOS, on the simulator.** Both `InuitHostUITests` accessibility audits
  passed on an iPhone 17 simulator running iOS 26.4. The tests found the
  buttons and text fields. On an iPhone SE (3rd generation) simulator the
  same audits passed, and edits survived a move between fields. Both
  screens drew a 343 × 844 point view into a 686 × 1688 pixel Metal texture.
  The simulator checks the accessibility tree, not spoken VoiceOver output.
- **iOS, on a phone.** At revision `27ac2bd`, an instrumented copy of the
  host was built in release mode for `aarch64-apple-ios`, signed and run on a
  physical phone. The host reported that the previous companion fixture attached and
  its initial data returned `0`. The probe found a Metal device and a
  1050 × 2532 pixel drawable, reported `1` when it set the same data again,
  and enumerated 12 accessibility controls. Programmatically calling
  `accessibilityActivate()` on the first control returned `false`; calling it
  on the first row's button returned `true` and the host received the
  `choose:0` event for `items[0]`. This was not a touch test, and it did not
  verify the software keyboard, text entry or composition.

  To run the probe on current data, use a temporary copy of the iOS host
  and, after `inuit_ios_set_data` in `ScreenViewController.viewDidLoad`,
  schedule a main-queue callback two seconds later. Find the holder in the
  controller view's subviews and its child with a `CAMetalLayer`; report the
  layer's device and drawable size. Set the same screen data again, enumerate
  the holder's `accessibilityElements` and their labels, then call
  `accessibilityActivate()` on the first control and on the first row's
  button (`Lake trail day_hike`). Log the return values and the host's event callback;
  exit after allowing the callback to run. Build the iOS library and the host
  for a physical device in release mode, sign with your own development team,
  install and launch it on a phone, and inspect its console output. The probe
  is temporary instrumentation, not a test in the checked-in host.
- **Android, on the emulator.** `libinuit_android.so` for arm64-v8a was built
  with the NDK, and the host app under `examples/phone/android` ran on an
  Android 15 emulator with software graphics. The host drew `.inui` files in
  Geist. A tap on the first row reached the host as an event. Tapping a field
  opened the keyboard. Typing `abc` sent a change event for each key.
  Hardware keys also inserted text, and Backspace removed a
  character. The emulator was turned to landscape and the screen was drawn again
  at the new size. The host was sent to the home screen and brought back, and
  the screen still showed its text. The companion screen with 24 rows, which is
  longer than the window, scrolled by a drag and went on scrolling by a fling.
- **Android, not checked.** Nothing ran on a phone with a graphics processor,
  where a finger is followed directly. An input method that composes text was
  not tried. On the emulator a frame took about six seconds while the Mac was
  busy; the app answered every touch and key at once, because its main thread
  does not wait for the drawing.
