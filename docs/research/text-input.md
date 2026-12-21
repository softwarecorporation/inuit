# Text shaping and input methods

Where should an input method put its candidate window when the caret sits
inside a ligature? A glyph number cannot answer that question. Several input
glyphs can become one [OpenType ligature](https://learn.microsoft.com/en-us/typography/opentype/spec/gsub),
but a text client such as [AppKit's `NSTextInputClient`](https://developer.apple.com/documentation/appkit/nstextinputclient)
must still answer geometry queries about **text ranges**.

In this checkout `inuit-text` looks up a glyph and an advance per character
(`crates/inuit-text/src/lib.rs:13–15,182–200`). Inputs display a value or
placeholder but do not handle typing (`docs/design/architecture.md:144–147`).
The contracts below describe other systems. The proposed changes are not
claims about Inuit's current support.

## What pair kerning misses

| Case | What the layout has to preserve |
| --- | --- |
| Ligatures | A font can replace several glyphs with one, or one with several. Preserve the source span even when the glyph count changes. [GSUB, lookup types 2 and 4](https://learn.microsoft.com/en-us/typography/opentype/spec/gsub) |
| Combining marks | Pair adjustment changes placement or advance for a pair. Attachment instead aligns anchors on a mark and a base, a component of a ligature, or another mark. Moving the pen alone cannot express those offsets. [GPOS, lookup types 2 and 4–6](https://learn.microsoft.com/en-us/typography/opentype/spec/gpos) |
| Arabic with Latin digits | Resolve paragraph embedding levels in logical order. Shape within level runs after rule I2, measure shaped widths, then reorder each broken line according to L1–L4. Reversing the input string loses the distinction between the direction of the paragraph and that of its runs. [Unicode Bidirectional Algorithm, §§3.4–3.5 and 6](https://www.unicode.org/reports/tr9/) |
| Vertical Japanese | A column can mix upright ideographs, sideways Latin and punctuation with a different vertical form. Orientation, substitution and pen advance are separate decisions. See [Unicode Vertical Orientation](https://www.unicode.org/reports/tr50/), [OpenType `vert`](https://learn.microsoft.com/en-us/typography/opentype/spec/features_uz) and [vertical metrics](https://learn.microsoft.com/en-us/typography/opentype/spec/vmtx). |

A shaping cluster records which input contributed to the output. HarfBuzz
can merge cluster labels during substitution. Unicode defines extended
grapheme boundaries independently of that font operation. For example,
`f` and `i` can form one glyph but remain two graphemes. Conversely, `a`
followed by U+0301 is one default grapheme even if the font draws two glyphs.
See [HarfBuzz cluster merging](https://harfbuzz.github.io/working-with-harfbuzz-clusters.html)
and [Unicode text segmentation, §3](https://www.unicode.org/reports/tr29/).
For a caret between `f` and `i`, a font can supply a coordinate inside
the glyph in its [GDEF ligature caret list](https://learn.microsoft.com/en-us/typography/opentype/spec/gdef).

## Three places to stop before drawing

**HarfBuzz: a shaped run.** Set the buffer's direction, script and language,
and provide input with source indices. [`hb_shape`](https://harfbuzz.github.io/shaping-and-shape-plans.html)
replaces the input in that buffer. Read the glyph IDs and clusters together
with each glyph's x and y offsets and advances. Draw at pen plus offset,
then move the pen by the advance. A break at a cluster flagged
`HB_GLYPH_FLAG_UNSAFE_TO_BREAK` requires reshaping both sides, not merely
slicing the glyph array. See the [buffer contract](https://harfbuzz.github.io/harfbuzz-hb-buffer.html)
and [directions including top-to-bottom](https://harfbuzz.github.io/harfbuzz-hb-common.html).
The project calls its license [Old MIT, with separate notices for some parts](https://raw.githubusercontent.com/harfbuzz/harfbuzz/main/COPYING).
Use this as a reference for run output, not a proposal to link it into the
Rust-only core (`AGENTS.md:12–15`).

**Parley: a paragraph.** The revision studied here uses HarfRust for shaping.
It builds a layout, breaks and aligns lines, then yields positioned runs to
the caller. A width change can reuse the layout. A text or style change
requires rebuilding it. The distinction matters when preedit text changes
on each keystroke. Parley is MIT or Apache-2.0, but its `no_std` build still
uses `alloc`. Reusing its scratch allocations is not the same as accepting
only caller-owned memory. See the [pinned Parley study](supporting-crates-toolkits.md#parley)
(`docs/research/supporting-crates-toolkits.md:152–155,161–181,188–195`)
and `AGENTS.md:12`.

**Core Text: an Apple system typesetter.** A [typesetter](https://developer.apple.com/documentation/coretext/cttypesetter)
can suggest a break and create a [line](https://developer.apple.com/documentation/coretext/ctline).
Each [run](https://developer.apple.com/documentation/coretext/ctrun) shares
attributes and direction and exposes glyphs, positions, advances, string
indices and a text matrix. Apple also exposes a [vertical forms attribute](https://developer.apple.com/documentation/coretext/kctverticalformsattributename).
For a host comparison, read the runs rather than asking Core Text to draw.
Record the face actually used before comparing glyph IDs. Keep Inuit's own
mask and scene paths (`docs/design/architecture.md:159–162,169–172`).

## What a focused field owes the input method

An input method editor (IME) can show provisional text, revise it and
finally accept a conversion. Apple calls the provisional text *marked*.
Wayland calls it *preedit*. The differences below affect how a host adapter
maps the same visible edit to the underlying document.

### macOS

[`NSTextInputClient`](https://developer.apple.com/documentation/appkit/nstextinputclient)
reports selection and marked ranges, accepts replacement text and maps points
back to indices. In [`setMarkedText`](https://developer.apple.com/documentation/appkit/nstextinputclient/setmarkedtext(_:selectedrange:replacementrange:)),
the new selection is relative to the inserted string. AppKit describes the
replacement relative to the existing mark, falling back to the selection
when there is no mark. `insertText` replaces specified content.
[`unmarkText`](https://developer.apple.com/documentation/appkit/nstextinputclient/unmarktext())
normally accepts the pending text. It is not a request to delete it.
For a range spanning lines, return the first fragment's rectangle in screen
coordinates and report the range it actually covers
([`firstRect`](https://developer.apple.com/documentation/appkit/nstextinputclient/firstrect(forcharacterrange:actualrange:))).

### Linux

On a compositor offering [Wayland `text-input-v3`](https://wayland.app/protocols/text-input-unstable-v3),
enable input for the focused field, send surrounding text, content type and
the cursor rectangle in surface-local coordinates, then `commit` the client
state. Surrounding text excludes preedit, is limited to 4000 UTF-8 bytes and
uses byte offsets for cursor and anchor. Client `commit` is distinct from
the server's `commit_string`.

Buffer incoming edits until `done`. Remove the old preedit, delete requested
surrounding text, insert committed text, compute the new surrounding text,
then insert and position the new preedit and process any requested action.
Even on a serial mismatch, apply the edits. Do not advance the protocol
object's current state as if the compositor had acknowledged the latest
requests. See [the protocol's `done` event](https://wayland.app/protocols/text-input-unstable-v3).

X11 has a different interface. With XIM preedit callbacks, a draw callback
describes a change by start, length in characters, replacement and caret.
`XmbLookupString` retrieves input through an input context. See the
[Xlib manual, Preedit Draw Callback and lookup functions](https://www.x.org/releases/current/doc/libX11/libX11/libX11.html).
For direct DRM/KMS, propose an explicit host input provider rather than
assuming a compositor exists (`docs/design/architecture.md:189–190`).

### Windows

Under Text Services Framework (TSF), the editor exposes an
[`ITextStoreACP`](https://learn.microsoft.com/en-us/windows/win32/api/textstor/nn-textstor-itextstoreacp).
Services can read and replace text, change the selection by character
position and ask `GetTextExt` for screen bounds. A
[`RequestLock`](https://learn.microsoft.com/en-us/windows/win32/api/textstor/nf-textstor-itextstoreacp-requestlock)
grant calls `OnLockGranted`. The application must not independently edit
the document while the service holds that lock. The
[store sink](https://learn.microsoft.com/en-us/windows/win32/api/textstor/nn-textstor-itextstoreacpsink)
receives text, selection and layout notifications. The separate
[composition sink](https://learn.microsoft.com/en-us/windows/win32/api/msctf/nn-msctf-itfcontextownercompositionsink)
reports start, update and end. Treat end as a lifecycle event, not a reason
to insert a second copy of text already written through the store.

### iOS

[`UITextInput`](https://developer.apple.com/documentation/uikit/uitextinput)
uses positions and ranges. `offset(from:to:)` counts UTF-16 units. The
client supplies caret and first-range rectangles and communicates changes
through the [input delegate](https://developer.apple.com/documentation/uikit/uitextinputdelegate).
[`setMarkedText`](https://developer.apple.com/documentation/uikit/uitextinput/setmarkedtext(_:selectedrange:))
replaces the previous mark or the selection. Its selection is relative to
the new mark. While [marked text](https://developer.apple.com/documentation/uikit/uitextinput/markedtextrange)
exists it contains the selection. After [`unmarkText`](https://developer.apple.com/documentation/uikit/uitextinput/unmarktext())
the marked range is `nil`.

### Android

A [view](https://developer.android.com/reference/android/view/View) supplies an
[`InputConnection`](https://developer.android.com/reference/android/view/inputmethod/InputConnection)
through `onCreateInputConnection`. Unlike iOS, selection and composing
region are independent. `setComposingRegion` marks existing text.
`setComposingText` replaces provisional text and `commitText` accepts a
replacement. `finishComposingText` removes composition state without changing
text or moving the cursor. For replacement, `newCursorPosition = 1` puts
the cursor after the inserted text and `0` at its start.

`deleteSurroundingText` counts Java `char` units, while
`deleteSurroundingTextInCodePoints` counts code points. Honor nested batch
edits before reporting selection changes. Send selection and composing
bounds through `updateSelection` and requested cursor geometry through
`updateCursorAnchorInfo`. See the [connection methods](https://developer.android.com/reference/android/view/inputmethod/InputConnection)
and [`InputMethodManager`](https://developer.android.com/reference/android/view/inputmethod/InputMethodManager).

## Proposed Inuit contract

Keep one editable view of the text per focused field. Store selection anchor
and active end, an optional composing span and a revision. Use UTF-8 byte
boundaries internally. Translate native units against that revision, never
against a glyph array. Keep the selection independent of the mark in the
core and enforce tighter rules in the adapter. Let the host distinguish
replacing a span, marking existing text, accepting it in place and explicitly
cancelling an edit. Do not infer cancellation from an empty mark.

For example, start with `A😀B` and select `B`. Its start is byte 5, UTF-16
offset 3 and code point offset 2. Replace the selection with provisional
`に`, revise it to `日本`, then accept it in place. The field should read
`A😀日本` once. Replay the same edit with a final replacement instead of
unmarking. Check both the visible string and the absence of a composing span.

Shape the visible text, including the mark. Keep source spans, face, glyph
IDs, both advances and offsets, writing direction and orientation in
caller-owned buffers. Build a separate map from legal text boundaries to
visual caret positions. Retain both visual choices at a directional boundary.
Use this map for hit testing, selection, preedit decoration and candidate
geometry. On capacity failure, report the error without publishing a partial
edit or mismatched geometry (`AGENTS.md:12–16`).

## Inuit takeaways and milestones

Borrow HarfBuzz's run data and Parley's separation of shaping from wrapping.
Use Core Text for comparison. Avoid one glyph per caret stop and one key
event per committed character. These are proposed checks against the
[existing milestones](../design/architecture.md#the-milestones), not changes to their status.

- **1–2, headless and Metal:** replay the conversion above and compare the tree, caret geometry and pixels with fixed fonts.
- **3–4, desktops and phones:** exercise each native contract with a real IME. Check candidate placement after scrolling and switching focus.
- **5, Space:** replay the same normalized edits without OS services. Test undersized buffers and retry.
- **6–7, fields and caching:** test a ligature, stacked marks, mixed Arabic and digits, and a vertical column. Rewrap at a second width and compare cached output with a fresh layout.
