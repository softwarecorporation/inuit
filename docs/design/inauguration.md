# Inuit in Inauguration

Inuit is to be written completely in Inauguration: that is the point of
`.inui`. A crate or a library in another language is used only as Inauguration
handles it. This document says what was tried, what Inauguration lacks today,
and the order in which the parts of Inuit move.

## What was tried on 2026-12-21

Inauguration was read at `b77db352`, the head of its `main` after pull request
#762, which added the command `in inuit`, a plugin and a library for `.inui`.
That command runs the Rust program `inuit` as a child process and binds the C
interface of Inuit's core into Inauguration's hosted runtime at `c378672`.

Two functions of Inuit's painter were written again in Inauguration: `distance`
and `coverage` of [`inuit-soft`](../../crates/inuit-soft/src/lib.rs). They take
and return 32-bit floats.

- **A 32-bit float is not accepted.** A function with a parameter of type `f32`
  is refused: `in: .in: unknown type in fn half_width parameter w`. This holds
  for `aarch64-apple-darwin` and for `x86_64-unknown-none`, with
  `--linkage static-lib --profile lean`.
- **The built-in `Float` is a 64-bit float, and it is not passed as a machine
  float.** A control function that multiplies two `Float` values compiles. On
  the Mac, the arguments arrive in integer registers and are moved into vector
  registers: `fmov d0, x0`, then `fmul d0, d0, d1`, then `fmov x0, d0`. That is
  not the C calling convention for a double, so another language cannot call
  the function as it is.
- **The guest target uses the vector registers.** For `x86_64-unknown-none` the
  same function is compiled to `mulsd %xmm1, %xmm0`. Space's guest has no such
  instructions to offer: the payload of Inuit for that target does its
  floating point in software, and it is position independent and has no
  relocations to apply at run time.
- **Integer code works.** The first estimate of Inuit's square root, which
  works on the bits of a float as whole numbers, was written in Inauguration,
  built as a static library for the Mac and called from a test in Rust through
  a C interface. The test passes. It says nothing about a distance or a
  coverage, because no float reached Inauguration.

That rules out the painter at this revision. The [language benchmark](../benchmarks/languages.md)
compares Inauguration with Rust and Zig on reading the companion data,
editing a UTF-8 field and sampling springs. The springs use 64-bit arithmetic
already. All 100 million pairs of position and velocity matched Rust bit for bit.

The benchmark passes pointers across C, not floating-point arguments. This
depends on details of `b77db352` that need checking when the compiler changes:

- `springs.in` reinterprets `Float` bits through two declarations the Mach-O
  backend emits as identity functions in the integer register `x0`.
- The host supplies the four loads and stores. A nested load in the second
  argument of `store8` overwrote the destination register, so the ports
  finish the load before calling the store.
- Calls within the object use fixed branch offsets. `run.sh` keeps helper
  functions in place because stripping one invalidated the branch to `data_parse`.

## What Inauguration needs before a drawing of Inuit can move

In the order in which each blocks the work:

1. **32-bit floats as the machine has them**: arithmetic, conversion between
   the bits of a float and a whole number, rounding to a whole number, and
   comparison, with the result of each step the same to the last bit as Rust
   gives. Inuit's pictures are compared pixel by pixel, so an approximation
   is not enough.
2. **The calling convention of C for floats**, so that a library written in
   Inauguration can be called from Rust, and a Rust library from Inauguration,
   with a float as an argument and as a result.
3. **Floating point in software for a guest with no vector registers**, for
   `x86_64-unknown-none`, and code that can be loaded anywhere in memory and
   run without a table of addresses to repair.
4. **Memory the caller lends**: a way to work in a block of memory that the
   caller gives, with no allocator of the language's own, and to say how much
   was needed when it runs out.

## The order in which the parts move

The numbers are the lines of Rust in each crate's `src`, and every line of
Rust in the crate with its tests, at `e21bbca`. The Rust that a part replaces
stays until its gate has passed for both consumers: Rover on a desktop, and
Space in a guest with no operating system.

| Step | Crate | Lines | What moves first | What must be the same at the end |
| --- | --- | ---: | --- | --- |
| 1 | `inuit` | 2,479 / 3,734 | The commands. The command `in inuit` stops running a child process and calls Inuit through a hosted interface instead. | Exit status, messages, element trees and pictures for fixed fonts, data and pictures. |
| 2 | `inuit-crepus`, `inuit-image` | 594 / 594 and 250 / 278 | What Inuit adds to the lowering of a template, and where it looks for a picture. The parser and the decoders of PNG and JPEG stay libraries. | The View IR, the answer to a malformed input, and the pixels of a picture. |
| 3 | `inuit-core` | 3,342 / 3,342 | Colours and the editing of a field, which are whole numbers; then the arithmetic, the working memory, the reading of JSON and the binding of data. | Offsets in UTF-8, the limit of nesting, the report of memory that ran out, and every step of the square root. |
| 4 | `inuit-soft`, `inuit-anim` | 370 / 704 and 240 / 391 | The springs need portable 64-bit conversions and a guest path. The painter needs 32-bit floats. | The bits of every distance and every coverage over the same points, the pixels of a frame and of a repainted region, and the trace of a spring. |
| 5 | `inuit-scene`, `inuit-layout`, `inuit-text` | 243 / 350, 1,006 / 1,324 and 1,471 / 1,691 | The records, then the rectangles of a layout, then the shaping of text. The reading of a font stays a library. | The records of 64 bytes and their order, every rectangle and clip, when a cache starts over, where lines break, kerning and the bytes of every mask. |
| 6 | `inuit-abi`, `inuit-payload` | 1,380 / 2,742 and 22 / 22 | Last among the crates a guest uses. The seven functions, their offsets and the ownership of memory do not change. | The binary for a target with no operating system, its relocations, its stack, the keycap fixture, the cache and the start of Space's guest. |
| 7 | `inuit-gpu`, `inuit-window`, the live host of `inuit` | 1,058 / 1,310 and 882 / 1,622 | What Inuit decides about events and presentation. Metal, Vulkan and the services of each system stay libraries that Inauguration binds. | The pictures of a graphics processor beside the pictures of the processor, with the tolerance of today, on real devices, and what Rover types, focuses and composes. |

## How a step is checked

The Rust that a part replaces is the measure, and it stays untouched until the
part has passed:

- **Numbers.** A function written in Inauguration is called beside the Rust
  one for the same inputs, and every result is compared to the last bit.
- **Pictures.** A screen drawn through the new part is compared pixel by pixel
  with the screen drawn through the Rust.
- **Both consumers.** Rover draws the same screen on a desktop, and Space runs
  the same payload in its guest.

Run `sh examples/bench-languages/run.sh` to check the shared workloads and
write the timings. The benchmark keeps the Rust layout as a baseline and
compares whole pictures as well as distances, coverages, byte traces and springs.
