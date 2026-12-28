# Retaining a guest frame

`inuit_render_cached(request, report, cache)` takes the same first two arguments
as `inuit_render`. Use it for a surface the guest can leave intact between
calls. Use `inuit_render` to composite over an arbitrary background. The cache
belongs at the C boundary: it sees both the input bytes before parsing and the
destination after painting. No layout or scene pointer survives a call.

Both paths measure text through `SingleFace`, even when a host build enables
shaping. This keeps line breaks and pixels identical on a cache miss. It does
not add host bidirectional shaping to the freestanding guest.

On x86_64 the third argument points to this 48-byte C layout:

| Offset | Field | Meaning |
| ---: | --- | --- |
| 0 | `data` (pointer) | Exclusive, initially zeroed cache memory |
| 8 | `len` (u32) | Bytes in `data` |
| 16 | `font_revision` (u64) | Zero checks the font bytes. A nonzero revision promises immutable font bytes for that revision. |
| 24 | `repainted` (u64) | Pixels in the rectangle cleared and repainted |
| 32 | `reused` (u32) | One when the whole frame was reused |
| 36 | `needed` (u32) | Cache bytes requested on `NO_ROOM` |
| 40 | `rasterized` (u32) | Glyph rasterizations this call |
| 44 | `measured` (u32) | Text measurements this call |

Keep the cache bytes untouched at the same address and length. Zero them when
resizing, replacing the renderer, or reusing the pixel address for a different
surface. Scratch is independent and disposable. The public structure has not
changed. The private bytes hold both documents, the font in revision-zero
mode, measured runs, glyph masks and the last successful frame.

## What survives an edit

A match on the documents, viewport, scale, font, face index, target address
and stride leaves the frame in place without using scratch. For a change to
one nonempty, unescaped string bound directly to text, Inuit checks every
byte outside that string and validates its replacement. It can then rebind
all uses of that string by byte offset, including when its length changes.
The host and guest share [Inauguration's byte comparisons](../../inaug/data/binding.in).
The guest looks up the changed range directly in its saved nodes and checks
the new text with Rust core's UTF-8 reader. It needs no host offset table.
Inputs, pictures, composite labels, `inuit` state and reader warnings rule
out this shortcut. So do grid tracks, grid placement and gaps that differ
from the stack's stored spacing. Layout reads those values from classes,
which the snapshot does not retain. Other edits read both documents again.

When either side of an edit uses these classes, the cache recalculates that
node and its ancestors. A switch from a grid to a column can otherwise keep
the old tracks even if the new text and child count match. The [guest tests](../../crates/inuit-abi/tests/cache.rs)
compare each edit with a fresh render. The [host test](../../crates/inuit/tests/grid.rs)
also checks the widths after switching back.

Either way, each node keeps the inputs used for drawing, layout probes,
placement, clip, warnings, positioned glyphs and its range of drawing
records. The cache copies text and glyphs, never pointers into scratch.
Changing a node invalidates its measurements and its ancestors'. A caret
move can keep the field's measurements. The layout engine checks the room,
position and clip before restoring a subtree, so a taller row moves the
rows below it. Only restored placements can reuse records. If either frame
uses tree order, the cache rebuilds the draw list. An [overlay or a collapsed
group](../../crates/inuit-abi/tests/cache.rs) can leave no group markers, yet
the list still lacks independent ranges for siblings.

For a deletion the cache normally moves removed draws behind the unchanged
suffix so the painter compares matching siblings. Inside a transform it
keeps the original order. Otherwise a removed mark could land after the
group's end and the painter would clear its local bounds on the screen
instead of repainting the transformed frame.

Both render paths use the current bound picture's pixel dimensions for any
unspecified width or height. The cache remeasures pictures and their
ancestors even when the binding name stays the same. Pictures and inline
text rebuild their records.
Moving the boundary between two bindings
can change a glyph's colour without changing the paragraph or its layout.
Without cells, the scene skips spaces, tabs, newlines and directional controls
when matching glyphs to the original byte offsets of the runs.
The cache keeps positioned glyphs and twelve bytes per span: the end offset,
letter spacing and font size. Variable fonts add two independent tables only
when a span overrides the parent: two bytes per span for weight and sixteen
for width, slant, optical size and italic together, before alignment.
During measurement, [one parser copy](../../crates/inuit-text/src/lib.rs#L909)
follows the spans in order. Each boundary restores inherited coordinates
before the next advance or pair adjustment. Ordinary labels use the original reader.
[Changes to weight or width](../../crates/inuit-abi/tests/cache.rs#L631)
remeasure the paragraph. A colour change reuses both positions and masks.
The cache keeps no reference to a run in scratch. A changed
boundary can split a kerned pair or a ligature. Even with identical ends,
[empty bindings can move text between styles](../../crates/inuit-abi/tests/cache.rs#L529).
Either change remeasures the paragraph. The gap belongs to the preceding
cluster and drops out at a line break. The ellipsis uses the parent style.
For mixed sizes, [Inauguration](../../inaug/layout/layout.in#L191) computes the
baseline and bottom from the largest local size. Initial placement and focus
replay use the same row calculation. Extra line height splits evenly above
and below the natural line.
When an inline link has focus, placement rebuilds its paragraph's cells in
scratch using the original wrapping width. The scene underlines each line
of the focused run. [Moving or clearing focus](../../crates/inuit-abi/tests/cache.rs#L239)
keeps the cached glyphs and masks. For links mixing Hebrew and Latin letters,
cached baselines locate each wrapped word. A comma or period between digits
stays inside the number. Placement replays spaces and four-space tabs because
they have no glyphs, then orders the ink and underlines within each row.
[Combining accents](../../crates/inuit-abi/tests/rtl_marks.rs#L47) belong
to the base letter's span even if a link ends between them. In mixed Hebrew
and Latin links, replay counts the pair as one glyph only when the font
can compose it. Zero-width marks in the same face travel with the base
through reordering and clipping. A missing or spacing mark still needs the
full cluster layout. For Latin capitals the guest can apply a `ccmp` class
rule that substitutes a single mark based on preceding glyphs in that cluster.
Within one positioning lookup, the first matching subtable wins. A later
lookup can replace an earlier anchor, even for the same base and mark.
The guest reads variable anchor offsets for both the base and
mark. Focus replay measures
spaces using the same font coordinates as the label, so a condensed space
does not extend the underline into its neighbour. It keeps those coordinates
across line breaks. A right-to-left mark separates Latin kerning pairs
without drawing ink. When a font supplies glyph classes but lacks a lower
accent, the link reserves the missing glyph's width before the upper accent.
In mixed Hebrew fields, a single mark on a Latin letter travels with that
letter. When the font supplies glyph classes but lacks the mark, its missing
glyph adds width to the same cell without adding a caret stop. A Hebrew
point after a Latin letter follows that letter's direction.
Plain fields keep a letter and its combining marks on one row even when
the letter alone exceeds the available width. [Vertical arrow tests](../../crates/inuit-abi/tests/keys.rs)
check movement across that break with no tracking or inline spans.
A [space carrying an accent](../../crates/inuit-text/src/tests.rs) stays
with its mark. It counts toward the word's minimum width, even though only
the accent paints. An ordinary space still ends the word.
A wrapped line ends at the last glyph's own advance,
without the kerning adjustment for its former neighbour on the next line.
The plain measurer applies kerning across an attached mark on a hyphen or slash
when the font's pair lookup ignores marks. An internal zero-width joiner and
the emoji presentation selector keep blank glyph slots without adding width.
A following accent [cannot attach across a blank slot](../../crates/inuit-text/src/tests.rs).
In a plain word of ASCII letters, joiners and accents, a pair lookup that
ignores marks can still kern two letters across a joiner and its accents
unless they form a ligature. If the letters wrap, the blank and the accents
return to the first letter's unkerned edge.
Joined emoji, skin tones and pairs of regional indicators share
[one caret interval per grapheme](../../crates/inuit-layout/tests/audit_space_wrap.rs).
In otherwise ASCII text, a letter, space or hyphen can kern with a following
letter across one or more joiners. When the pair wraps, the joiners stay
with the first character at its restored pen.
A joiner at the end of a plain single-face grapheme keeps its blank glyph
slot even after an accented letter or a missing picture. HarfRust groups
a joiner with a following pictograph for shaping. If the editor sees two
graphemes, they [split the cluster's advance](../../crates/inuit-text/src/tests.rs)
without adding tracking or allowing a line break between them. The guest
uses the editor's Unicode boundary tables to recognise this case.
Before a line feed, terminal joiners share the preceding left-to-right
cell's stop. The line feed keeps its own cell. With Hebrew on another
row, this replay needs a nonblank base. When Latin and Hebrew rows each
end in one or more joiners, a Latin-only paragraph can also have a ligature.
Each joiner keeps its glyph slot even when it shares the last letter's cell.
The guest reads the measured glyph boundaries, places the shared glyph once
and divides its advance among the letters. A retained frame can use the
same glyph indices because that paragraph stays in source order.
Without joiners, a left-to-right field with zero tracking can replay a
ligature in separate ASCII and Hebrew-only paragraphs. The guest checks
the font's Latin substitutions against the measured glyphs before using
scratch. A kerned space can replay when each Latin word occupies one
glyph. The space consumes no ink slot and keeps only pairs on its row.
If the space wraps alone before a newline, the measured row ends still
identify its row without a glyph baseline. The ligature on the previous
row recovers its unkerned advance. A separate three-letter paragraph can
share this replay if the font's full substitution lookup selects the
measured two-letter pair ahead of any competing triple and the remaining
letter matches the next glyph. The space consumes no part of that pair.
Without ligatures the measured ends also handle ordinary ASCII words
and spaces in separate paragraphs from Hebrew, with zero tracking and
no tabs. A space on its own row has no kerning with the previous word.
Printable ASCII punctuation such as `!` stays at level zero in its own
ASCII paragraph. It does not change the visual order of a later Hebrew
paragraph, even across blank lines. This replay requires one measured
slot per character and does not extend the alphabet for mixed labels.
On this path a missing Hebrew letter still occupies one slot. With a
missing Hebrew glyph, a separate three-letter paragraph can also use a
verified two-letter ligature followed by one ordinary letter, even without
a kerned space. Other Latin words must still occupy one glyph each.
When every Hebrew letter maps to the missing glyph, the guest also
replays separate paragraphs with one verified Latin cluster apiece and
no spaces or tabs. It uses the missing glyph's advance for each letter.
Missing Latin glyphs and different substitutions keep the logical stops.
Kerning uses the next measured Latin glyph or space, and the
interior stops divide the cluster advance before adding the row pen.
It skips spaces and tabs as bases because a wrapped blank can have no ink
on the base's row. Measured row ends preserve blank-only wraps before
reordering the Hebrew row, including when letter spacing is nonzero.
In a plain word of ASCII letters and zero-width joiners, the font can
join two or three letters inside the word. For example, in `of‍fice` a
font that chooses `ff` leaves the `i` for the next glyph. Each letter
keeps a share of the advance, with its joiners in its source byte range.
The host fits the cluster with its kerning, then restores the row's last
advance after wrapping. The guest [replays those edges](../../crates/inuit-text/src/tests.rs)
without storing invisible glyphs. Shaping records joined ligatures and
joiners on spaces or hyphens, so wrapping need not scan the hidden tail
again. A final joiner stays blank even when an earlier pair in the word
formed a ligature. The field still rebuilds the last cell so the
marked range ends at the letter's edge. Repeated joiners after an ordinary pair
before more text keep their blank slots. Marks and styled spans stay on
their existing paths.

In otherwise ASCII text, each [zero-width space](../../crates/inuit-text/src/tests.rs)
keeps a blank glyph slot and a separate caret stop. Letters kern across it
and recover their own advances when the pair wraps. The gap adds only
tracking, and no width at the end of a row before an ellipsis-only row.
When the font classifies a following Latin accent as a mark, the space
and accent share one tracking interval but keep separate caret stops.
If wrapping separates stacked marks from their base, an isolated row uses
the font's default (`DFLT`) mark anchors. A following Latin letter supplies
the script on the same row, or across a break for leading marks. Before
ASCII digits or punctuation, marks at the start of a paragraph can stack
when the primary font lists the same positioning features for Latin and `DFLT`.
`inuit-layout-gap-script` chooses the script from the
neighbours and the wrapped row. Rust reads the font tables only when the
decision needs a feature comparison.
New bases and controls end the stack. After a line break moves a run of
zero-advance glyphs with nonnegative tracking, the next row can stop at
the first cluster beyond its width. Negative tracking, separators and
soft breaks still require the full search.
Only kerning lookups that ignore marks can adjust the surrounding letters.
For more than 253 intervening blanks, the pair keeps its adjustment
across a wrap: HarfRust 0.12's `set_glyph_flags` skips ranges longer
than 255 glyphs, including both letters.
Adjacent gaps keep individual stops even between kerned letters. If a row
holds only gaps, one Inauguration call searches the stored pens and counts
the rows to replay without rounding tracking again. It tests whether the
next letter fits alone or with its neighbour. With zero or negative
tracking a shorter run cannot bring the letter closer. The breaker copies
only full rows before the line limit and leaves the final row for ordinary
wrapping. It needs no extra scratch.
Kerned nonletter pairs across multiple gaps and ligatures
still need the host's cluster boundaries. The guest checks the face before
excluding a pair: Geist Mono leaves `fi` separate, while Instrument Sans
can form `ffi` even though it has no `ff` ligature.

For fields and focused links, `plain_cells` counts Unicode scalars rather
than UTF-8 bytes. Without a line limit it borrows the output buffer for
shaping, saves two pen positions and a line number per scalar, then writes
the cells over the temporary shapes. With a line limit it allocates cells
only for visible text. The last field stop includes the spacing before an
ellipsis, but the ellipsis has no stop of its own. If even the ellipsis cannot
fit on a one-line field, leading spaces keep their stops and tracking.
Each wrapped row ends at the last letter's own advance, without kerning
against the next row. The [scratch test](../../crates/inuit-text/src/tests.rs)
compares both paths when the limit hides nothing and checks a one-line budget.

In a [single-line field](../../crates/inuit-abi/tests/field.rs#L47), a Latin
letter and an accent that the font combines share one caret interval. The
interval covers both UTF-8 sequences. The snapshot omits caret cells, so
replay rebuilds them for a non-ASCII selection or marked range even when its
endpoints haven't moved. One selection can cover several visual runs.
The guest reserves no separate caret cell for joiners attached to a letter.
It keeps room for a joiner after a directional control, where the joiner can
have its own stop. A [mixed field with 1,024 attached joiners](../../crates/inuit-layout/tests/audit_space_wrap.rs#L104-L115)
fits in 160 KiB of layout scratch and retains all 1,025 stops.

In a [multiline field](../../crates/inuit-layout/tests/audit_space_wrap.rs),
a missing accent on a Latin letter or space can add the font's missing-glyph
advance. Measurement and caret replay use the same span, available width and
field line height, even when the font's natural line height is taller.
The accent stays with its base even across one or more zero-width joiners.
A clamped ellipsis adds no caret stop.
Plain text without a span still gives a missing nonspacing mark zero advance.

In an unclamped multiline field with Hebrew, Latin and digits, the guest
resolves levels across soft wraps and orders each row separately.
[Inauguration](../../inaug/layout/rtl.in) scans the borrowed text once for
scalar and blank counts, empty paragraphs and adjacent blanks. In the same
call it compares the measured glyphs and rows with those counts and either
declines replay, uses baselines or requests measured ends. The shaper still
checks the font before sharing a glyph between stops. A paragraph
made of spaces or tabs alone has no ink, but it still needs a row. A line
feed keeps a zero-width stop on the row it ends, even
on an empty row. The next paragraph resolves its own direction. A trailing
blank moves to the paragraph edge but keeps its level for selection. This
replay needs one glyph per nonblank in one face. In a right-to-left field
without tracking, zero-advance joiners after a Hebrew letter at the end of
a right-to-left paragraph share the letter's stop before the line feed.
When only Hebrew paragraphs end in joiners and measurement folds
repeated joiners into one cell, the guest copies
the row limits backwards into the reserved scalar slots before visual
ordering. The copy has no space to grow. Empty or invalid byte ranges
fall back to logical stops.
When Latin and Hebrew paragraphs both end in joiners before a line feed,
the guest orders whole clusters, even with tracking. A Latin paragraph
consisting of a letter and one combining mark before those joiners keeps
one stop for the cluster if the face composes the pair into one glyph.
The stop spans the original bytes, including the mark. The guest reads
wrap boundaries by measured cell because one stop can cover several cells.
After a caret change the guest normally rebuilds the stops from the measured
baselines without wrapping again. A tab can wrap onto a row with no ink.
For these Hebrew endings, a wrap between adjacent spaces can also leave
a row with no ink. Its measured end keeps that row in the visual order.
Even when both rows have ink, a soft wrap can fall between two spaces or
tabs. The guest replays the measured boundaries for these ambiguous breaks
and orders the cells in place. It keeps one bit per scalar for row changes,
using 256 stack bytes for up to 2,048 scalars and temporary scratch for
longer runs.
Neither path copies retained visual glyphs a second time.

Shaped host frames keep a [record per directional run](../../crates/inuit/tests/composition_runs.rs).
For plain cells the scene counts and draws touching selection rectangles
of equal vertical extent as one fill, even
across direction changes. It does the same for marked text. [Gaps stay
clear](../../crates/inuit-scene/tests/caret.rs) and overlaps still blend twice.
If the field or any ancestor scales or rotates, the scene keeps each original
edge because the rasterizer samples it after mapping to device pixels.
For multiline Hebrew input, the guest builds the new run in the unused
end of the record cache when it fits. Switching back to scratch as soon
as the records fit can leave no room for a new glyph outline. If padding
the old run would overlap the new one, the guest aligns a copy instead,
using scratch left after building glyphs and reserving space for paint.
If the copy does not fit, the guest compares the runs without padding.

For a multiline input containing only Hebrew letters in one face, the guest
reverses each measured row independently and aligns its right edge to the
widest row. An ellipsis appears on the left without adding an insertion
point, even when the font [draws three periods](../../crates/inuit/tests/shaped_fields.rs).
When only that marker fits on the first and last allowed
row, the guest skips a second pass over the hidden letters. A [1,024-letter
field](../../crates/inuit-layout/tests/audit_space_wrap.rs) fits in 32 KiB of
layout scratch. In a right-to-left input with Latin letters and a zero-width
joiner, the guest can reuse single-line visual order when the whole run
fits after substitution. If a missing joiner made the plain text wrap,
the guest retries with the complete run before checking its width. If only
the final Latin letter needs another row after a joiner, it can wrap to the
right edge of the first row. The guest never splits a shared ligature.
For a Hebrew prefix, [Inauguration](../../inaug/layout/layout.in) checks
the Latin word through Rust letter runs and font lookups. Both kerning
and visual replay use that decision. With a joiner and mapped
combining marks, the guest keeps the measured breaks and moves the Latin
cells and their ink together to the left of the Hebrew on each row. The
marks share their base's stop. Short rows align to the widest row. This
path excludes potential ligatures and rows sharing a line with three fallback dots.
A one-line clamp can hide a suffix, so it skips these shortcuts.
Other mixed rows and fonts missing both
the ellipsis and the period use the ordinary multiline path.

When a [one-line clamp leaves only an ellipsis](../../crates/inuit/tests/shaped_fields.rs),
the host keeps the shaper's empty cell list. The marker represents no source
bytes, whether the font draws it as one glyph or three periods. Three
periods typed into the field keep their separate selection stops.

Between ASCII letters in plain text, a right-to-left mark followed by one
or more supported combining accents (U+0300 through U+036F) shares the
accents’ tracking interval. The mark starts at the far edge and the accents
start halfway back, even with negative tracking. The mark wraps with the
accents and adds no stop when the line limit hides them.

For a single-line field, the plain measurer can resume at the last placed
glyph and advance over trailing spaces and tabs. It still probes the prefix
when there is no reliable glyph position, for example after composition.
With [four endpoints on blanks](../../crates/inuit-layout/tests/audit_space_wrap.rs)
in 4,096 bytes of `abc `, the freestanding renderer needed 375,991 bytes
of scratch instead of 1,436,935. Both rendered the same pixels and returned
`NO_ROOM` one byte below their minimum. This includes parsing and paint.

Repeated probes of a simple right-to-left field reuse the first probe's
visual glyphs and caret cells. For the [4,096-scalar field](../../crates/inuit-layout/tests/audit_space_wrap.rs)
at 96 × 32, the Linux release build used 414,464 bytes instead of 680,704
for cold layout, measured by the change in `Scratch::used()` after parsing.
Borrowing the previous frame still took 544 bytes. The flat guest's full
`inuit_render` needed 633,442 bytes instead of 899,682. Only layout fits
the test's 512 KiB budget.

Single-line ASCII fields with `ff`, `fi` or `fl` recover insertion points from the
placed glyphs. The [cache test](../../crates/inuit-abi/tests/cache.rs) compares
each cell with a full replay, including tabs, spaces and disabled substitutions.
Skipping the temporary pen array saves 12 bytes per character. The field still
keeps the cells for hit testing when it has no focus.

In single-line fields, a change between Hebrew and ASCII letters starts a
directional run even without a space. The [field replay](../../crates/inuit-abi/tests/field.rs)
checks the caret and selection at each boundary, including ligatures next
to Hebrew. The [hit test](../../crates/inuit-abi/tests/rtl_marks.rs) compares
the visual stops with the shaped host. Leading blanks leave the first letter
to set the paragraph direction. In a right-to-left field, each trailing blank
extends the selection left of the origin by its advance plus letter spacing.
Missing spacing characters move with their visual cells, even when the
font gives them zero advance. If negative tracking takes the final RTL pen
past the origin, ink aligns to a line of width zero. Insertion stops keep
the signed pen positions for typing and selection.

In mixed Hebrew and Latin fields, a tab advances four spaces and breaks
kerning. Beside letters or at the field edge, directional marks take their
own direction. A zero-width space inherits the previous cell's direction,
or the paragraph direction at the start. Joiners stay in the preceding
grapheme. A final invisible cell has a stop but no extra letter spacing.
Up to two adjacent invisible controls can sit between ASCII or Hebrew
letters or at either field edge. A zero-width
joiner after a directional mark or zero-width space shares one spacing
step with it, with a separate stop halfway through that step. A pair of
joiners on a letter stays in that letter's grapheme.

Before an invisible control, a Latin letter at the start of the field or
just after Hebrew can carry one composed or supported attached mark.
After a control, the final ASCII letter can carry a Hebrew point or a
diacritic that canonically composes with at least one ASCII letter.
The letter and mark need not compose: a grave accent can attach to `q`.
If the font lacks a noncomposing mark in U+0300–U+033F, the missing
glyph stays in the letter's cell. This stops before U+0340, which can
normalize to a grave accent that the font does supply.
A mapped U+0305 can draw back from the pen after the final letter.
FreeSerif selects the overline width with a Latin `locl` rule on the
preceding base class. Unlisted classes keep the original glyph. This
path requires a static font with GPOS, no matching anchor on the result,
zero advance before and after substitution.
With adjacent controls, only the final letter immediately after the pair
can carry a mark. A mapped composition must stay intact or split back
into exactly the original base and zero-advance mark. The field can
use an intact composition outside the plain repertoire
(Geist's `ỷ`) or attach the mark when the composition is missing
(Instrument Sans's `E` plus tilde). Both keep one source cell. The field
checks ligatures against the surviving glyph: `f` followed by `í` across
transparent controls need not join as `fi`. In a variable font this
requires an intact accent that no Latin composition lookup can split.
An uncomposed mark normally prevents a join across controls. A final `j`
with a dot below can join as `fj` or `ffj` after two transparent controls
when a static font supplies both ligatures and neither anchors the dot.
The zero-advance dot stays at the pen after the ligature, as in FreeSerif.
An overline after `i` can use the same pen when both `fi` and `ffi`
keep its default width without an anchor. If the font lacks the overline,
the missing glyph advances the pen without adding a stop. The font can
prefer `ff` to `ffi`, leaving the mark on a separate `i` cell. A triple
without its corresponding pair cannot use this replay.
Variable fonts need a fixed set of substitution
and positioning lookups. A mapped mark must be Latin. A missing Hebrew
point uses the missing glyph's advance without adding a caret stop.
The guest rounds the difference between varied anchors once.
Inauguration places the mark
from the pen after the base, subtracting the base advance in font units
before scaling. Caret stops use the whole cluster advance.
The last letter may itself be precomposed in Latin-1 or Extended-A if a
static font splits it into its exact ASCII base and zero-advance mark and
the base cannot join across the controls. Both glyphs share one source
cell. In a variable font the guest accepts a final Latin letter only as
one mapped glyph, without GSUB feature variations, Latin `ccmp` coverage
on that glyph or a ligature across the controls.
This precomposed case excludes earlier pairs that the plain cache might
join. A separate final mark allows earlier pairs: replay splits cached
ligatures before checking whether they can join the accented letter.
If the font rejects replay, the cells stay in source order and negative
tracking must not shift the selection as though the ink had reversed.
Other fields share the plain shaper's Latin pair table. If the font has a
composed glyph the plain shaper cannot reproduce, or a coverage-based `ccmp` rule
replaces the base, the field keeps its old source order. The same
applies if `liga` can absorb that letter across a transparent control.

The field and plain shaper use the same Latin `liga` lookup. When a
transparent control interrupts `ffi` or `ffl`, the field replays the font's
rules in order, even if the cache already joined two adjacent letters.
Geist chooses `ff` followed by `i`; Instrument Sans joins all three.
Each source grapheme keeps a selectable share of the resulting glyph.
A non-joiner, tab or change of direction prevents a substitution across it.
In plain text a non-joiner at the end of a letter shares that letter's
caret stop at the end of the field or before font-supported combining marks.

When a mixed word falls back to source order, the host replay uses the
same [plain glyph positions](../../crates/inuit-text/src/lib.rs) as the guest.
The layout's cells distinguish shaped text from a plain replay. Enabling
shaping in the host build alone must not move a selection boundary.

The [visual field pass](../../crates/inuit-layout/src/rtl.rs) positions Hebrew
marks on a copy of each cluster. The logical glyphs stay in source order so
inline colours and caret offsets still refer to the original text. The pass
orders up to 32 zero-advance marks, prefers the font's `hebr` positioning
tables and checks whether a dot itself serves as a base. Missing glyphs and
longer clusters keep their original offsets. Fonts that substitute the base
letter or join it to a point can still differ from the host. Run
`cargo test -p inuit-abi --test rtl_marks -- --ignored` with `INUIT_RTL_FONT`
set to the path of DejaVu Sans to compare glyph IDs, positions and widths.

The same test measures cold layout for 1,024 copies of `שָׁ`. Counting
caret cells while checking the script avoids 2,048 unused cells for the
marks. On arm64 macOS, layout used 205,568 bytes instead of 320,256 after
parsing. Both runs placed 3,072 glyphs and exposed 1,024 cells. The Linux-built
flat guest rendered the same pixels in 415,616 bytes instead of 530,304,
bringing the complete frame under 512 KiB.

Multiline fields keep those cells. Layout rounds the caret down to a
grapheme boundary before scrolling. For a nonempty selection or marked range,
the scene rounds the start down and the end up. This covers the same letters
as the [host scene](../../crates/inuit-abi/tests/scene.rs) without allocating
a second cell buffer.

If distinct font sizes share a sixteenth-pixel mask
bucket in either frame, the scene visits the glyphs in order again so the
first size wins as it does in `inuit_render`.
On a mask miss both render paths use the [same outline reader](../../crates/inuit-text/src/raster.rs#L68).
Changing weight copies the font parser without building a shaping instance
or a kerning cache. Removed axes return to their font defaults, so
[removing a width override](../../crates/inuit-text/src/tests.rs#L289) restores the original mask.

A different node count, viewport or scale starts layout and record building
over. A changed font, face index or revision also discards the text and mask
tables. An interrupted rebuild cannot supply a partial snapshot to a retry.
For flat multiline Hebrew edits without inline spans, the old and new draw
lists may each fit the record partition but not fit together. After layout
copies the previous glyphs, the cache reserves the new text and aligned
glyphs in the snapshot and tries its unused tail before frame scratch.
The old list stays available for damage comparison and the mask pool
keeps its full capacity.

For a grouped frame with a multiline selection or marked text, the cache
can stage the complete draw list at the unused end of the mask pool if
neither the spare records nor scratch can hold it. New masks must fit
below that list. If the final list exceeds the record partition, the cache
keeps the pixels and record count for exact hits but no partial list.
The next edit repaints the whole surface. Grouped frames already rebuild
their runs, so no node needs the discarded records.
A new target or stride needs a full paint, as do a new font or viewport.
Otherwise the painter clears the bounding box of the old and new changed
records to zero and replays intersecting layers in order. When the count
changes, Inuit pairs the identical trailing records first so inserting a
glyph does not dirty every row after it. Row padding is untouched.

## Sizing the cache

After the header and optional font copy, Inuit divides the cache in aligned
eight-byte words. Records get one eighth and the index gets a slot's share
per 256 remaining bytes. A third of the balance holds the node snapshot,
the rest the documents and text and mask payloads. Rounding within each
partition keeps a new slot from shrinking the snapshot. Binding offsets use
zero for an absent string because JSON strings start after a quote.
Snapshot offsets and counts use 32 bits, matching the maximum
length of the buffers the caller can supply. Only measured runs and masks
accumulate across frames. On
`NO_ROOM`, grow and zero the cache if `cache.needed` is nonzero, otherwise
grow scratch to at least `report.needed`. Retry; a later allocation can
request more space.

For a previous companion fixture at 390 × 844 points, scale 2, the original
screen and a one-character edit fit in **176,992 bytes** with a nonzero revision,
or **950,240 bytes** with the Arial copy and alignment. Five alternating
Mac runs of `frame --immutable-font` found the same capacities each time:
181,120 bytes at `3f7e2a3` and 176,992 with the narrower snapshot fields.
Both repainted 125 pixels. These numbers exclude scratch and framebuffers.

Running the freestanding payload directly on Linux, a 200-cell grid at
600 × 400 with a nonzero font revision needed 867,648 bytes instead of
890,232. One byte less returned `NO_ROOM`. Changing `gap-px` to `gap-x-2`
and back matched a fresh render both ways. The payload grew by 328 bytes.

## Measuring a changed frame

The `inuit-abi` example `frame` takes the output path of `inuit ir
examples/companion/CompanionScreen.inui --for-inuit` as its argument. Run in
release mode from the workspace root on macOS. It uses Arial, discards five
warmups and reports medians of 31 samples. `warm` switches targets to force a
full paint. `hit` repeats that request on the same target. `change` times
the cached call for `Ridge map` → `Ridge map!`, the host benchmark edit.
`replacement` replaces the `Lake trail` label.
Both check the pixels against a fresh render outside the timer. `flat-repaint`
times the painter alone without aligning the tail. The example also searches
for a cache capacity that holds the original frame and the edit.
Pass `--immutable-font` to test a nonzero revision. Timed mask requests include
lookup and outline work; the other record work excludes those requests.

With the previous fixture on the shared Mac, five alternating runs of `c597ee8`
and the retained renderer gave these medians of the 31-sample medians.
The insertion repainted 125 pixels instead of 92,418. The replacement
repainted the same 3,926 pixels in both versions.

| Arial, time in µs | Before | Retained |
| --- | ---: | ---: |
| Insert `!`, check font bytes | 260.4 | 55.2 |
| Insert `!`, immutable font | 216.0 | 29.5 |
| Replace a word, check font bytes | 153.6 | 68.1 |
| Replace a word, immutable font | 113.5 | 39.5 |
| Unchanged, check font bytes | 27.6 | 26.6 |
| Unchanged, immutable font | 1.5 | 0.9 |

Checking the font accounts for about 26 µs even when no pixels change.
Use a nonzero revision only if the guest can keep that promise.
