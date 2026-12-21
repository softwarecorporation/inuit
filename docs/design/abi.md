# The interface of a guest

A guest that is not written in Rust calls Inuit through five C functions. This
document publishes what a guest needs to call them: the version, the size and
place of every field, and how much stack and working memory to lend. The test
`crates/inuit-abi/tests/layout.rs` checks the sizes and the places against the
code, so this document cannot drift from it without a test failing.

## Version

The interface is version 1. A change that a guest must notice, such as a field
that moves or a function that takes more, makes a version 2. A function that is
added leaves version 1 as it is.

## The functions

All five take their arguments as a program compiled for System V AMD64 does:
the first argument in RDI, the second in RSI, and the code of the result in EAX.

| Function | RDI | RSI | What it does |
| --- | --- | --- | --- |
| `inuit_render` | `RenderRequest` | `RenderReport` | Draws a screen with the processor. |
| `inuit_export_scene` | `RenderRequest` | `SceneExport` | Reads and lays a screen out, and describes its scene. `pixels` and `stride` are not read. |
| `inuit_paint` | `PaintRequest` | a `uint32_t`, which receives how many records there are, or null | Draws any list of records with the processor. |
| `inuit_edit` | `EditRequest` | `EditReport` | Changes the text of one field as the keyboard would. |
| `inuit_render_cached` | `RenderRequest` | `RenderReport` | Draws a screen as `inuit_render` does, and keeps what a later frame can use in a cache the caller owns, given in RDX. [`guest-cache.md`](guest-cache.md) describes it. |

The codes are `OK` 0, `INVALID` 1, `BAD_DOCUMENT` 2, `UNSUPPORTED` 3, `NO_ROOM` 4
and `BAD_FONT` 5. Nothing unwinds, and nothing is allocated: a call that runs
out of working memory returns `NO_ROOM` and says how much it needed.

## The structures

Every structure has the layout of a C structure with the default packing of
System V AMD64. Each field is at the offset named, in bytes from the start.

`RenderRequest` is 88 bytes, aligned to 8.

| Offset | Field | Type |
| --- | --- | --- |
| 0 | `view_ir` | pointer to the View IR, as JSON |
| 8 | `view_ir_len` | `uint32_t` |
| 16 | `context` | pointer to the JSON object that binds the screen, or null |
| 24 | `context_len` | `uint32_t` |
| 28 | `width`, `height` | two `float`, in points |
| 36 | `scale` | `float`, device pixels per point |
| 40 | `font` | pointer to a TrueType or OpenType font file |
| 48 | `font_len` | `uint32_t` |
| 52 | `font_index` | `uint32_t`, the face to draw with |
| 56 | `scratch` | pointer to the working memory |
| 64 | `scratch_len` | `uint32_t` |
| 72 | `pixels` | pointer to the pixels |
| 80 | `stride` | `uint32_t`, the bytes from one row to the next |

`RenderReport` is 20 bytes, aligned to 4: `code` at 0, `node` at 4, `needed`
at 8, `records` at 12 and `warnings` at 16, each a `uint32_t`.

`SceneExport` is 68 bytes, aligned to 4.

| Offset | Field | Type |
| --- | --- | --- |
| 0 | `size` | `uint32_t`, 68 |
| 4 | `version` | `uint32_t`, 1 |
| 8 | `code` | `uint32_t` |
| 12 | `node` | `uint32_t`, the position of the node that was refused |
| 16 | `needed` | `uint32_t`, the working memory needed when the code is `NO_ROOM` |
| 20 | `width`, `height` | two `uint32_t`, in device pixels |
| 28 | `scale` | `float` |
| 32 | `records` | `uint32_t`, how many records there are |
| 36 | `record_offset` | `uint32_t` |
| 40 | `record_size` | `uint32_t`, 64 |
| 44 | `masks` | `uint32_t`, how many pages of glyph masks there are |
| 48 | `pictures` | `uint32_t`, how many pages of pictures there are |
| 52 | `page_offset` | `uint32_t`, where the first page description is |
| 56 | `page_size` | `uint32_t`, 32 |
| 60 | `used` | `uint32_t`, how many bytes of working memory the scene used |
| 64 | `warnings` | `uint32_t` |

`PageExport` is 32 bytes, aligned to 4: `format` at 0, `width` at 4, `height` at
8, `stride` at 12, `offset` at 16, `length` at 20, and two unused `uint32_t` at
24 and 28. `format` is 1 for a page of glyph masks, one byte of coverage per
pixel, and 2 for a picture, red, green, blue and alpha per pixel.

`PaintRequest` is 72 bytes, aligned to 8.

| Offset | Field | Type |
| --- | --- | --- |
| 0 | `records` | pointer to the records, 64 bytes each |
| 8 | `records_len` | `uint32_t`, in bytes |
| 16 | `pages` | pointer to the page descriptions, the masks first and then the pictures |
| 24 | `masks` | `uint32_t` |
| 28 | `pictures` | `uint32_t` |
| 32 | `base` | pointer to the bytes the offsets of the pages count from |
| 40 | `base_len` | `uint32_t` |
| 48 | `pixels` | pointer to the pixels |
| 56 | `stride` | `uint32_t` |
| 60 | `width`, `height` | two `uint32_t`, in pixels |

`EditRequest` is 56 bytes, aligned to 8: `text` (a pointer) at 0, `text_len` at
8, `caret` at 12, `anchor` at 16, `op` at 20, `inserted` (a pointer) at 24,
`inserted_len` at 32, `extend` at 36, `out` (a pointer) at 40 and `out_len` at
48. `EditReport` is 16 bytes, aligned to 4: `code`, `needed`, `caret` and
`anchor`, each a `uint32_t`.

## Units

Lengths in the records and in the pages are in device pixels as 32-bit floats.
The origin of the screen is its top left corner, and y grows downwards. A
colour is `0xRRGGBBAA`, with an alpha that is not multiplied in. A pixel of the
output is four bytes: blue, green, red and an unused byte. Positions in the
text of a field are byte offsets where a character of UTF-8 starts.

## Stack

A guest lends the stack out of its own. On a 64-bit target with hardware
floating point, in a release build, the least stack that drew and exported the
companion screen, the keycap, the fixture under `examples/scene` and a screen
nested 22 levels deep was 20,480 bytes, and 16,384 bytes overflowed. The
reader refuses a document nested deeper than 48 levels, and the lowering of a
tree is written on an explicit stack, so no screen makes the need grow further.
The face of a font alone takes 6,784 bytes of that.

The payload for x86_64 does its floating point in software and has not been
measured. Lend it 64 KiB until it has been measured in the guest where it
runs. `cargo run --release -p inuit-abi --example stack -- <bytes> [levels]`
measures it again on a host.

## Working memory

The working memory holds the tree, the layout, the records, the glyph masks
and the pages. Its size is the caller's choice. A call that needs more returns
`NO_ROOM` and says how much it needed at that moment, which is a lower bound:
the caller lends that much and calls again.

| Screen | Bytes used | With |
| --- | --- | --- |
| The keycap, 64 by 24 points at scale 1 | 30,700 | Geist |
| The fixture under `examples/scene`, 160 by 140 points at scale 1 | 49,988 | Geist |
| The companion screen of Rover, 390 by 844 points at scale 2 | 748,600 | Geist |
| The launcher search of Space | 104,000 | as Space measured it |

Inside a guest every glyph mask is a page of its own, where a host packs them
into one page. The companion screen has 253 records and 82 pages there, and
most of its working memory is room that vectors took as they grew.

`inuit_export_scene` writes how much a screen used to `used`, and the test
`crates/inuit-abi/tests/stack.rs` keeps the stack small.

## What the functions never do

They reach nothing from outside: no symbol, no syscall, no device and no clock.
They write nothing in their own code or constants, so the payload can be
mapped read-only. They keep no pointer after a call returns, and every buffer
is the caller's. A scene that was exported lasts until the working memory is
used again.
