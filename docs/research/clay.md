# Clay: a layout study

Clay is a single-file C library that lays out a two-dimensional interface and outputs a flat list of
render commands. It does not draw. Nic Barker wrote it, and its README says the output "can be easily
composited in any 3D engine" ([`README.md` L2-L12](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/README.md#L2-L12)).
It is used from C and C++ and through bindings for Odin and Rust
([`README.md` L546-L553](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/README.md#L546-L553)).
This study reads its source for what a layout engine needs when there is no operating system.

## Facts

| Item | Value | Source |
| --- | --- | --- |
| Repository | `https://github.com/nicbarker/clay`, default branch `main` | Clone under `/tmp`, `git branch -a` |
| Revision read | `e6cc36941ab2af5d81107617039d6f527a1c660b`, committed 2026-05-20T02:17:58Z | `git log -1 --format=%cI` in the clone |
| License | zlib/libpng license. `LICENSE.md` begins "zlib/libpng license" and "Copyright (c) 2024 Nic Barker"; the same text ends `clay.h` | [`LICENSE.md` L1-L3](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/LICENSE.md#L1-L3), [`clay.h` L5034-L5058](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L5034-L5058) |
| Latest version | `clay.h` line 1 says `VERSION: 0.14`. The newest tag is `v0.14` | [`clay.h` L1](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1), `git ls-remote --tags` |
| Language required | C99, C++20 or MSVC. No Rust | [`clay.h` L34-L41](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L34-L41) |
| Size | `clay.h` has 5,058 lines and 303,701 bytes. `README.md` has 2,810 lines. The checkout of the top-level files is 768 KB | `wc -l`, `wc -c`, `du -sh` in the clone |
| Headers used | `<stdint.h>`, `<stdbool.h>`, `<stddef.h>`, plus `<emmintrin.h>` or `<arm_neon.h>` for a hash | [`clay.h` L13-L22](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L13-L22) |
| Rust binding | Crate `clay-layout` 0.4.0, published 2025-06-03, license field "non-standard" | `https://crates.io/api/v1/crates/clay-layout`, read 2026-12-21 |

## Lessons for Inuit

Clay shows that a layout engine needs nothing from an operating system: it needs a block of memory
supplied by the caller, floating-point arithmetic and three freestanding C headers, and it calls no
libc function. Everything lives in arrays indexed by 32-bit integers, every capacity is fixed before
layout starts, and running out of room reaches an error handler instead of an allocation. The output
is a flat array of plain command records that any painter, on a CPU or a GPU, can read in order. For
Space, Inuit's layout engine could be shaped the same way in Rust with `alloc`: a caller-owned buffer,
a reset point per frame and a text-measuring callback with a cache. Clay cannot be linked into Inuit,
because Inuit is written in Rust only, and its rules are too simple for a `.crepus` screen: it has no
grid layout, no text shaping and it wraps text at ASCII spaces.

## Drawing

Clay does not draw. `Clay_EndLayout` returns a `Clay_RenderCommandArray`, a capacity, a length and a
pointer to `Clay_RenderCommand` records
([`clay.h` L786-L818](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L786-L818)).
A record holds a bounding box, a union of rectangle, text, image, border, clip and overlay data, a
`userData` pointer, the element `id`, a `zIndex` and a command type. The types are `NONE`,
`RECTANGLE`, `BORDER`, `TEXT`, `IMAGE`, `SCISSOR_START`, `SCISSOR_END`, `OVERLAY_COLOR_START`,
`OVERLAY_COLOR_END` and `CUSTOM`
([`clay.h` L763-L784](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L763-L784)).

The records are written by one depth-first walk that also positions the elements
([`clay.h` L2716-L3193](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2716-L3193)).
The walk uses an explicit stack, so a deep tree cannot overflow the call stack
([L3137-L3173](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L3137-L3173)).
A clipped container writes `SCISSOR_START` before its children and `SCISSOR_END` after them
([L3057-L3072](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L3057-L3072),
[L2900-L2906](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2900-L2906)).
A text element writes one `TEXT` command per wrapped line, each with a slice of the original string
([L2976-L3003](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2976-L3003)).
A border writes one `BORDER` command and one `RECTANGLE` command for each border drawn between
children ([L2837-L2890](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2837-L2890)).

By default, an element whose whole box lies outside the layout dimensions writes no command. The test
is in `Clay__ElementIsOffscreen`, and `Clay_SetCullingEnabled` switches it off
([`clay.h` L2561-L2571](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2561-L2571),
[L4915-L4920](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4915-L4920)).
The list holds at most `maxElementCount` commands. When it is full, `Clay__AddRenderCommand` calls
the error handler once with `CLAY_ERROR_TYPE_ELEMENTS_CAPACITY_EXCEEDED` and drops the command
([L2546-L2559](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2546-L2559)).

The repository ships renderers for raylib, SDL2, SDL3, GLES3, cairo, sokol, termbox2, a terminal, a
web canvas, HTML, Win32 GDI and Playdate (`git ls-tree HEAD renderers/`). Each reads the same command
list. A program can call Clay directly with no driver, compositor or operating system. The
renderers need what their backend needs: the GLES3 renderer needs an OpenGL context, GDI needs Windows.

## Text and layout

Layout is declared, not retained. Each element takes a `Clay_LayoutConfig` with a direction
(`LEFT_TO_RIGHT` or `TOP_TO_BOTTOM`), four `uint16_t` paddings, a `uint16_t` child gap, a child
alignment on each axis, and a size rule per axis
([`clay.h` L312-L358](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L312-L358)).
The size rules are `FIT(min, max)`, the default, which sizes an element to its children; `GROW(min,
max)`, which fills the parent; `FIXED`; and `PERCENT`
([`README.md` L1381-L1393](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/README.md#L1381-L1393)).
There is no grid, no wrap of children onto several lines and no baseline alignment.

The layout runs in six steps, all inside `Clay__CalculateFinalLayout`
([`clay.h` L2573-L3193](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2573-L3193)):

1. Closing an element already adds its children's sizes along its axis, takes the largest across the
   axis, adds gaps and padding, and clamps the result to the element's minimum and maximum
   ([L1867-L1974](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1867-L1974)).
2. Sizes are settled along x in a walk that visits parents before children. A `PERCENT` child takes a
   share of the parent minus padding and gaps. If the content is too large, the largest resizable
   child shrinks first, down to its minimum, and nothing shrinks when the parent clips on that
   axis. If there is spare room, `GROW` children grow, the smallest first, up to their maximum
   ([L2281-L2513](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2281-L2513)).
3. Text is wrapped to the width found in step 2 ([L2583-L2636](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2583-L2636)).
4. The new text heights are propagated up the tree ([L2645-L2691](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2645-L2691)).
5. Sizes are settled along y, and floating roots are sorted by z index ([L2693-L2714](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2693-L2714)).
6. Children are placed from the parent's padding corner with alignment, and the commands are
   written ([L3097-L3183](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L3097-L3183)).

Clay cannot measure text itself. The program passes one function with `Clay_SetMeasureTextFunction`,
which receives a `Clay_StringSlice` that is not null-terminated and a text configuration, and returns
a width and a height
([`clay.h` L4057-L4062](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4057-L4062),
[`README.md` L641-L649](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c60b/README.md#L641-L649)).
Clay caches each measurement under a hash of the text, its address and length for a string literal or
its bytes otherwise, the font id, the font size and the letter spacing, and drops an entry that no
frame has used for more than two generations
([`clay.h` L1594-L1623](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1594-L1623),
[L1663-L1686](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1663-L1686)).
The cache holds 16,384 measured words by default ([L1151](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1151)).

Wrapping breaks a text only at the bytes for space and newline, and measures each word with the
callback ([`clay.h` L1720-L1765](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1720-L1765)).
A word wider than its container is placed alone on a line
([L2606-L2612](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2606-L2612)).
A tab is not a break. Shaping, bidirectional order and line breaking between words of a script that
does not use spaces are left to the measure function, which only ever sees one word. A `lineHeight`
setting replaces the measured height, and `textAlignment` aligns the wrapped lines
([L2105](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2105),
[L2982-L2988](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2982-L2988)).

Scrolling belongs to an element with a clip configuration and a child offset. The program may move
the offset itself, or call `Clay_UpdateScrollContainers` before `Clay_BeginLayout`. That function
moves the innermost scroll container under the pointer by ten times the wheel delta, drags it with
the pointer, and keeps a momentum that loses five percent a frame
([`clay.h` L4241-L4352](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4241-L4352)).
It works on the boxes of the previous frame. The `deltaTime` argument only advances a timer for the
drag momentum ([L4335-L4341](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4335-L4341)).

## Element tree

A screen is a function that calls macros between `Clay_BeginLayout` and `Clay_EndLayout`. `CLAY(id,
declaration) { ... }` expands to a `for` loop that runs once: it opens an element, configures it,
runs the body with the children, and closes the element in the loop's increment
([`clay.h` L115-L151](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L115-L151)).
`CLAY_TEXT(text, config)` opens a text element ([L162](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L162)).
Loops and conditions are ordinary C. Nothing is retained between frames except what the program
keeps.

Every element is one `Clay_LayoutElement` in an array in the arena. Its children are 32-bit indices
into one shared array, and its declaration is copied into it
([`clay.h` L1212-L1229](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1212-L1229),
[L2112-L2115](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2112-L2115)).
A text element keeps a pointer to the text it was given and does not copy it ([L2108](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2108)).

An element's id is a hash of its name string ([L1436-L1449](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1436-L1449)).
`CLAY_IDI("Item", index)` hashes the name with an index, and a local id hashes the name with the
parent's id, so a component can be reused
([L1451-L1472](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1451-L1472), [L89-L96](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L89-L96)).
A hash map from id to element stores each element's final box, its hover callback and the generation
in which it was seen ([L1269-L1282](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1269-L1282),
[L3090-L3091](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L3090-L3091)).
Boxes and hover states are therefore one frame old.

## Input

Clay handles one pointer and no keyboard. The program calls `Clay_SetPointerState` with a position
and a button state before layout. Clay walks the previous frame's roots from the highest z index,
tests the stored boxes, skips elements outside their clip rectangle, calls each hover callback and
records the ids under the pointer
([`clay.h` L4084-L4176](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4084-L4176)).
The button state passes through `PRESSED_THIS_FRAME`, `PRESSED`, `RELEASED_THIS_FRAME` and
`RELEASED` ([L4163-L4175](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4163-L4175)).
The README notes that a box comes from the last frame, and suggests laying out twice for a
frame-accurate result ([`README.md` L372-L373](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/README.md#L372-L373)).
Focus, key events and text entry do not exist in the public function list
([`clay.h` L928-L1030](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L928-L1030)).

## Headless rendering

Clay has no renderer and no headless mode. Its output is data, so a test can declare elements between
`Clay_BeginLayout` and `Clay_EndLayout` and read the commands without a window. The repository includes
`examples/cairo-pdf-rendering`, which writes a PDF (`git ls-tree HEAD examples/`), and a WebAssembly
build with imported measure and scroll functions ([`clay.h` L1398-L1404](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1398-L1404)).

## Phones, embedded devices and no_std

What Clay needs from a program: one block of memory of at least `Clay_MinMemorySize()` bytes.
`Clay_Initialize` carves a context and the persistent arrays from it and records a reset offset
([`clay.h` L4183-L4212](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4183-L4212),
[L2245-L2263](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2245-L2263)).
Every `Clay_BeginLayout` moves the arena's bump pointer back to that offset and carves the per-frame
arrays again ([L2220-L2243](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2220-L2243),
[L4355-L4357](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4355-L4357)).
I found every arena allocation in those two functions and nowhere else, so Clay allocates nothing
after `Clay_Initialize`. Each allocation starts at the next 64-byte boundary and reports
`CLAY_ERROR_TYPE_ARENA_CAPACITY_EXCEEDED` when the arena is too small
([L3981-L3996](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L3981-L3996)).
`Clay_MinMemorySize` computes the size by running the same code against an arena of unlimited
capacity and adding 128 bytes
([L4027-L4046](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4027-L4046)).
The README gives about 3.5 MB for 8,192 elements as its own estimate
([`README.md` L10](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/README.md#L10)).

What Clay needs from a standard library: nothing beyond the three headers above. A search of `clay.h`
for `memcpy`, `memset`, `malloc`, `free`, `sqrt`, `pow`, `floor` and `ceil` found one match, a
comment ([L937](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L937)).
It needs no driver, compositor or operating system. The hash of dynamic text uses SSE2 on x86-64 or
NEON on ARM64, and `CLAY_DISABLE_SIMD` removes that
([L17-L22](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L17-L22),
[L1474-L1590](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1474-L1590)).
A freestanding x86-64 guest has SSE2.

Limits to know: 8,192 elements and 16,384 measured words by default, changeable before
`Clay_Initialize` ([L1150-L1151](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1150-L1151),
[L4933-L4958](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4933-L4958)).
Scroll containers are capped at 100 and transitions at 200 with no setter
([L2251-L2252](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2251-L2252)). Clay
keeps one global current context, and the README says not to render two instances on different
threads at once ([L1149](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L1149),
[`README.md` L575-L579](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/README.md#L575-L579)).
It ships with a Playdate example and a WebAssembly build (`git ls-tree HEAD examples/`). The Odin
binding redeclares the C structs as Odin structs and imports prebuilt static libraries for Windows,
Linux, macOS and WebAssembly
([`bindings/odin/clay-odin/clay.odin` L1-L40](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/bindings/odin/clay-odin/clay.odin#L1-L40)).
Inuit is written in Rust only, so it cannot include `clay.h`. The Rust crate `clay-layout` wraps the
C library; I did not read how it is built.

## What Inuit should borrow

1. A caller-owned arena with a size computed before layout and a reset point that each frame returns
   to. Nothing else allocates.
2. Arrays of plain records joined by 32-bit indices, with capacities fixed up front and an error
   handler with typed errors when one overflows, and a tree walk with an explicit stack.
3. A flat command list in paint order, with scissor begin and end commands, that a CPU painter and
   a GPU painter can both read.
4. One text-measuring callback behind the layout engine, with a cache keyed by text, font, size and
   spacing, and entries dropped after a few unused frames.
5. Local ids hashed with the parent's id, so a component written once works in a list.

## What Inuit should avoid

1. Wrapping at space and newline bytes. Inuit's text needs Unicode line breaking and shaping before
   measurement, so its measure callback should receive shaped runs, not words.
2. Fixed lists for scroll containers and transitions that a program cannot grow, and hit testing
   against the previous frame's boxes.
3. A global current context, and the C source itself, which Inuit cannot use.

## Not verified

- I did not build or run Clay or measure its speed or memory. The figures for both are the author's.
- I did not read the Rust binding's source or how it builds `clay.h`, nor every renderer under
  `renderers/`.

## Sources

All read on 2026-12-21.

- Clay at `e6cc36941ab2af5d81107617039d6f527a1c660b`: `clay.h`, `README.md`, `LICENSE.md`, the file
  tree and the binding READMEs, cloned from `https://github.com/nicbarker/clay`. Also
  `https://crates.io/api/v1/crates/clay-layout`.
