# Inuit in Inauguration

Inuit is to be written completely in Inauguration: that is the point of
`.inui`. A crate or a library in another language is used only as Inauguration
handles it. This document says what was tried, what Inauguration lacks today,
and the order in which the parts of Inuit move.

Companion measurements in this report use a previous fixture, not the current example data.

## Native application binding

The [native package](../../bindings/inauguration/) links Inuit from this checkout.
An `.in` view names its own text and integer fields. Both snapshots and live
windows use that view. A window passes the event name back as a borrowed String
and redraws with the state the app returns. The package owns the string layout,
JSON encoding and frame buffers. This application path is separate from the
engine migration below.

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

## The benchmark with 32-bit floats

Inauguration `0ed6b598` adds `f32`. The [historical language benchmark](../benchmarks/languages.md)
uses it for distance and coverage, both CPU paints and the companion layout.
Rust and Inauguration exchange the bits through memory, so these checks
do not require the C calling convention for floating-point arguments or
results. The benchmark also compares the companion data, a UTF-8 edit and
64-bit springs. At `b77db352` all 100 million pairs of spring positions
and velocities matched Rust bit for bit.

The benchmark passes pointers across C, not floating-point arguments. This
depends on details of `b77db352` that need checking when the compiler changes:

- `springs.in` reinterprets `Float` bits through two declarations the Mach-O
  backend emits as identity functions in the integer register `x0`.
- At `b77db352` the host supplied loads and stores. The native compiler at
  `0ed6b598` emits them directly, so the driver no longer supplies them.
- Calls within the object use fixed branch offsets. `run.sh` keeps helper
  functions in place because stripping one broke the old data reader.

The [data benchmark](../../examples/bench-languages/data.in) now calls
`inuit-core`’s JSON parser through native bindings on every iteration. The
compiler represents borrowed document, value and writer handles as `Int`.
Only the binding knows their layout. The keys and action prefix are native
`String` literals, and the handles expire when `in_data` returns.

## The parts of Inuit in Inauguration

The functions of [`inuit-core`](../../crates/inuit-core/src/edit.rs) that edit
the text of a field as a keyboard does are written again in Inauguration, in
[`inaug/input/edit.in`](../../inaug/input/edit.in): `boundary`, `insert`,
`delete_backward`, `delete_forward`, `move_caret` and `select_all`. A character
is one Unicode scalar value and a position is a byte offset in UTF-8, as in the
Rust.

The Rust stays where it is, as the measure of the code in Inauguration. Inuit
calls `insert` through `inaug/input/edit.in` when the build has linked the library,
and every other function that writes the text of a field goes the same way, as
[the core reads through Inauguration](#the-core-reads-through-inauguration)
says. `move_grapheme` also calls `inuit-edit-grapheme-step` for forward and
backward movement. The scalar editor rounds each distinct selection endpoint
down to a UTF-8 boundary once. Deleting a selection inserts an empty span;
deleting at a collapsed caret finds the adjacent boundary instead. The shared
replacement checks capacity before writing text or moving the caret.

Each function takes the text as a pointer and a length, the caret and the
anchor as byte offsets and the text to insert as a pointer and a length. It
writes the new text, the new caret and the new anchor into memory the caller
lends, and it allocates nothing. The memory for the new text must not overlap
the text or the text to insert. Every argument and every result is a 64-bit
integer.

| Function in `inaug/input/edit.in` | Arguments after the text and its length | Returns |
| --- | --- | --- |
| `inuit-edit-boundary` | `at` | The position nearest to `at` that starts a character, or the end of the text. |
| `inuit-edit-insert` | `caret`, `anchor`, the text to insert and its length, `out`, `room`, `new-caret`, `new-anchor` | 0, or the room needed. |
| `inuit-edit-delete-backward` | `caret`, `anchor`, `out`, `room`, `new-caret`, `new-anchor` | 0, or the room needed. |
| `inuit-edit-delete-forward` | `caret`, `anchor`, `out`, `room`, `new-caret`, `new-anchor` | 0, or the room needed. |
| `inuit-edit-move-caret` | `caret`, `anchor`, `direction`, `extend`, `new-caret`, `new-anchor` | 0. |
| `inuit-edit-grapheme-step` | `caret`, `forward` | Byte offset one extended grapheme back (0) or forward (1), after rounding the incoming caret down. |
| `inuit-edit-select-all` | `caret`, `anchor`, `new-caret`, `new-anchor` | 0. |

In `move_caret`, `direction` is 0 for one character back, 1 for one character
forward, 2 for the start of the text and 3 for its end. Replay uses 4 and 5
internally for Option-left and Option-right. These moves skip separators
and cross one run of graphemes containing a Unicode letter, number or `_`.
The public `inuit_edit` request codes are unchanged. When `extend` is not 0
the anchor stays and the selection grows or shrinks; otherwise nothing stays
selected.

The three functions that write a new text return 0 once it is written. When
the room lent is too small, they write nothing and return the room they needed,
as [`Scratch`](../../crates/inuit-core/src/scratch.rs) gives `Full` in Rust.

The room is the length of the new text. Both entry points use
`inuit-private-edit-splice` to copy the prefix, insertion and suffix with
`memcpy`. The helper skips empty spans because their pointers can be null.
The next byte belongs to the next allocation in the arena.

Inauguration emits a global symbol even for this private helper. The old
name `splice` collided with Bionic's `libc.a` under `+crt-static`. With
NDK r27d and Android API 35, both x86_64 and arm64 linked as PIE and as
static executables after the rename. All 121 public bindings still resolved.

### How it is built and checked

The build of [`inuit-inaug`](../../crates/inuit-inaug/build.rs) compiles the
files of `inaug/` and links them when it finds Inauguration's compiler. `in` is
looked for in a folder of the PATH and in `~/.cargo/bin`. For `edit.in` the
command is this, with `in 0.9.322` when this was written, and with the target
that cargo builds:

```sh
in compile --path edit.in --target native --target-triple aarch64-apple-darwin --linkage static-lib --profile lean --out libinuit-edit.a
```

Each file that no other file imports becomes one static library in the folder
of the build. Its source is copied there first, because the compiler keeps a
cache in a folder `target` beside what it compiles, and nothing may be written
into `inaug/`.

Nothing is built, and the Rust of every part is called, in four cases. The
build says which way it built, in a warning of `inuit-inaug`, and writes the
same to `inauguration.json` in the folder of the build:

- `INUIT_INAUGURATION` is `off`. A machine that has the compiler can so be
  shown to build as one that has it not. The compiler is then not looked for.
- The compiler is not found. The message says how to install it. The
  [shared compiler search](../../crates/inuit-inaug/compiler.rs) watches
  existing directories on `PATH` and `~/.cargo/bin` up to the first `in`,
  plus that executable. Cargo can then notice an earlier installation or a
  replaced symlink even when the new binary is older. Watching a missing
  file would rerun the build script on every build. The optional Linux
  [GLES binding](linux-display.md#desktop-gles) uses the same search.
- The compiler has no static library for the target. With the releases `0.9.322`
  and `f771dbe2` it has one for `aarch64-apple-darwin` and for targets of ELF,
  such as `x86_64-unknown-none` and `x86_64-unknown-linux-gnu`, and for none of
  iOS, of Mac Catalyst, of Android or of Windows.
- The compiler is not of the generation that has the type `f32`. The release
  `0.9.322` is one: it would leave a load and a store of one byte to be
  provided and write calls that the linker cannot repair. The build says so
  when the compiler refuses the type. When the small file that uses the type
  cannot be built for another reason, the build gives that reason instead.

A file is also left out on its own when the compiler cannot build it, or when
its new library cannot be put in the folder of the build, since an older
library must not be linked in its place. The message names it and gives the
reason.

A file is left out too when a function its binding declares is missing from
the ELF object's global symbols or the Apple Silicon compiler's `__.SYMDEF SORTED`
archive index. The build reads both formats without an external tool. Other
archive formats still rely on the linker. For `x86_64-unknown-linux-gnu`, the
compiler at `60f62d6d` writes an object whose only global symbol is `main`.
With that revision the default build reports the missing function and falls
back to Rust. With `f65ca486`, Linux links 22 sources in 15 libraries. The
required build rejects either a missing compiler or a partial set of libraries.

The tests of the build script are in
[`crates/inuit-inaug/tests/build_script.rs`](../../crates/inuit-inaug/tests/build_script.rs),
which includes it as a module, since Cargo compiles no build script as a test.
They try on small files and folders what the script does with a compiler: that
an object which lacks a function the binding declares is refused, that a
library which cannot be put in place is reported, that every place of the
compiler is a candidate, that the file of the compiler found is watched and
not a file that is missing, that what the compiler said is read only from a
whole object of JSON, and that a probe which failed for another reason is not
taken for a missing type.

The script reads the report of the compiler with `serde_json`. That is a
dependency of the build script alone: it is compiled for the machine that
builds and never for the target, and no crate of Inuit depends on it through
`inuit-inaug`. Before, a scanner written for the purpose read a report that
was cut short after `"success": true` as a success, and stripped the spaces
from a message that was not JSON, so that a compiler without the type `f32` was
not named as such.

For a target of Apple the compiler writes an archive. For a target of ELF it
writes one relocatable object under the name of the library, and the build
puts that object into an archive in the format of GNU, with a table of its
symbols. A linker reads it as a library, and the payload can hold it.

The files of `inaug/` need a compiler of the generation that has the type
`f32`. The first of it is the revision `0ed6b598` on the branch
`inuit-compiler-f32-c-abi` of Inauguration, and the compiler installed on this
Mac is `60f62d6d` on its `main`. Such a compiler also loads and stores one byte
by an instruction on the Mac, writes a relocation for each call from one
function to another, and keeps the first argument of a call whose second
argument is a call. A small file that uses the type says whether the compiler
is of that generation, and one that is not builds nothing. The release
`0.9.322` is not. A compiler is told apart by its revision and not by the
number it gives of itself: the installed one still says `0.9.322`.

The crate [`inuit-inaug`](../../crates/inuit-inaug/src/lib.rs) binds the
libraries to Rust. [Source discovery](../../crates/inuit-inaug/sources.rs) reads
`inaug/<subsystem>/<name>.in` for both the build and the guest tests. The stem
must be unique across subsystems: it names the configuration, the archive
for an import root, and the binding. Moving a file keeps those names stable.
The binding is a
file of the same name in `crates/inuit-inaug/src/`, as
[`edit.rs`](../../crates/inuit-inaug/src/edit.rs) is for this one. The build
script of the crate links a library into every program that uses the crate and
sets the configuration `inauguration_<name>` for the file and for every file
whose functions the library holds; otherwise it links nothing, and a binding
gives `None`. It lists the bindings itself, so a new piece needs no change to
any other file. `extern c fn` declares a call to a separately linked library.
Keep control flow in `.in` and expose only the library operations needed at
the boundary. A supported source language alone does not guarantee that a
package will link for a freestanding target.

A file can import another with `import "./name.in";`. The compiler then puts the
functions of both into the library of the first, which is how the strings of
the JSON reader use the working memory. A file that another file imports is not
linked on its own,
because its functions are then in the library of the file that imports it and
linking both would define them twice. The configuration of such a file is set
when a library that holds it is linked, so its binding gives the functions from
that library. Two libraries cannot both import one file, because the tests link
them into one program and the linker would find each function of that file
twice. When `inaug/data/number.in` and `inaug/animation/spring.in` both imported
`inaug/data/float.in`, the linker of this Mac reported `duplicate symbol
'_float-keep'`, `'_float-top'` and `'_inuit-float-from-word'`, once in the
object of each library, and linked the program all the same. So each of the two
files now makes the number it needs under its own name.

With the compiler installed on this Mac, a call from one function of a
library to another carries a relocation, as the revision `0ed6b598` was the
first to write. So the linker may remove a function that nothing uses, and
every call that remains still ends where it should. A binding declares only
the functions that Rust calls, including the
[prediction and confirmation checks](../../inaug/animation/clock.in) for the macOS window
and [band boundaries](../../inaug/scene/scroll.in) for the software painter.
Each is declared once, by the binding of its file. With `0.9.322` a call was a
branch to a fixed distance, and every binding had to name every function of
its library, or the linker removed a function and the calls around it ended in
other code. The first painter that drew through `inaug/layout/paint.in` alone
crashed for that reason, before the compiler changed.

`inaug/layout/layout.in` imports `stack.in` for typed gap counts, remaining
room and alignment, and `style.in` for class names. The latter imports
`decimal.in` and `soft.in`. All five build into one library. Two libraries
linked into the same program still cannot both import one file. The language
benchmark imports `stack.in` with the engine's native libraries disabled.

`inuit-layout-stack-bounds` resolves each axis before the stack lays out
its children. A fixed size takes precedence over a limit and uses both style
bounds. A limit alone uses only the maximum. Subtracting the inset gives
the inner room, floored at zero. Only a fixed axis makes that room a fixed
size for its children. An unconstrained axis leaves both output words alone.

For a wrapping row without a fixed width, `inuit-layout-wrap-room` takes
the limit from stack sizing. If the parent gives no limit, a finite maximum
on the row can still make it wrap. Without either bound the row keeps one
line. The row applies its minimum before subtracting padding and borders,
so an empty line with zero room still differs from an unbounded line.

`stack-balance` subtracts the measured children and their gaps from the
available length. A negative result tells the stack how much to shrink.
Child measurement clamps it to zero, while overflow centering keeps its sign.
`inuit-layout-balance` returns the difference directly for a positive zero
gap. All other gaps use `stack-balance`, including negative zero because
subtracting negative zero from negative zero gives positive zero.

Text, stacks and grids reserve space for the border inside the box. Rust
selects the four border widths or repeats the uniform width. `inuit-layout-inset`
adds each width to the padding on that edge before layout sums opposite sides.

Leaves, wrapped rows, stacks and grids call `inuit-layout-box` from `final_box`.
Each dimension takes its minimum if it falls below it, otherwise its maximum
if it exceeds it. This order matters when the minimum exceeds the maximum.
Both paths return positive zero for a nonpositive or NaN result. Rust keeps
the position of the box.

Stacks and grids use the same scroll bounds. After padding and size limits,
`scroll-limit` measures how far the content extends past the viewport.
`scroll-offset` clamps the requested position to that distance. Placement
records both values and moves the children by the applied offset.

Text, stacks and grids use `inuit-layout-overflows` for warnings. A length
exactly half a device pixel beyond the available room still fits. Compare
against the rounded sum of room and tolerance, without subtracting first.

The build script also sets the configuration `inauguration_bytes` when a linked
library calls `load8` or `store8`. The crate then lends it the two functions,
for the first reason under [What Inauguration could not
do](#what-inauguration-could-not-do).

[`crates/inuit-core/tests/inauguration.rs`](../../crates/inuit-core/tests/inauguration.rs)
calls every function through C beside the Rust function, with the same inputs:

- texts whose lengths cover every rest of a word of eight bytes, and characters
  of one, two, three and four bytes, alone and mixed;
- every caret and every anchor at every byte of each text, so inside a
  character and across characters, at each end of the text and beyond it;
- seven texts to insert, from nothing to one with every length of character;
- a room one byte too small for every new text.

Every byte of the new text and both offsets must be the same. The test also
checks that a function with too small a room writes nothing, and that one with
enough room writes nothing beyond the room it needed. Without the library the
test prints one line and passes.

With the compiler installed the tests find the libraries by themselves:

```sh
cargo test -p inuit-core --test inauguration -j 2 -- --nocapture
cargo test -p inuit-core --test inauguration-color -j 2 -- --nocapture
cargo test -p inuit-core --test inauguration-scratch -j 2 -- --nocapture
```

The tests `inauguration-*-guest` in `inuit-abi` compare the answers of the Rust
with the code that runs without an operating system. Their [shared runner](../../crates/inuit-abi/tests/common/guest.rs)
copies the source and its imports into a temporary folder, so the compiler's
cache stays there too. It asks `in` for a relocatable `x86_64-unknown-none`
object. That code still does arithmetic on fractions in software and uses no
vector registers. The [C harness](../../crates/inuit-abi/tests/guest/harness.c)
reads the object's symbol table and calls the functions in its `.text`.

```sh
cargo test -p inuit-abi --test 'inauguration-*-guest' -j 2 -- --nocapture
```

With `qemu-system-x86_64` on the PATH, clang (Xcode's clang on a Mac) compiles
the [shim](../../crates/inuit-abi/tests/guest/qemu/shim.c) and the unchanged
harness together without a standard library. `rust-lld` from the Rust toolchain
links them at `0x200000`. NASM puts that binary, the object and one file of
cases into a [Multiboot image](../../crates/inuit-abi/tests/guest/qemu/boot.asm).
QEMU loads it at `0x100000`. The stub enters long mode and enables SSE for C.
The shim gives `main` the two embedded files and memory for this boot. It sends
text to port `0xe9` (`-debugcon stdio`) and the result to `isa-debug-exit` at
`0xf4`. A successful boot must both exit with status 1 and print the kind and
nonzero count from the case file with zero differences. Status 1 alone can
also mean that QEMU could not start. A QEMU from Homebrew may name a folder
of OpenSSL that is not installed; the runner then looks for its library once
in the folders that are. Each command has three minutes to finish.

When QEMU is absent or `INUIT_GUEST_ARCH=1` is set, a Mac tries `/usr/bin/arch
-x86_64` (Rosetta on Apple Silicon) with the same harness and the system library.
A missing tool or runtime prints a reason and skips the comparison locally.
Linux CI installs QEMU and NASM before the workspace tests and sets
`INUIT_GUEST_REQUIRED=1` so a skipped comparison fails the job. The image and tools are
for these tests alone. Neither a program nor the payload links the shim.

### Custom path controls

Implement [`Control`](../../crates/inuit-scene/src/control.rs) and lend
`register` a slice of registrations. Each names a path image by node index,
its accessible label and its action. Use a path as the sole child of a button.
Registration copies the nodes, labels and actions into caller scratch. It
fills automatic and fit dimensions from `measure` in device pixels. Fixed
dimensions and layout limits still apply. Register again after a size change.

Lay out `registered.screen()` and use that layout for `press` and `draw`.
`press` returns false on a miss or an ordinary button. Two controls can share
the same action and source because [input follows the hit node](../../crates/inuit-scene/tests/control.rs).
`draw` asks each nonempty control for local path commands in quarter pixels.
Pass the returned screen to the usual scene builder. The registration and
control never enter a record. Applications that skip registration pay no
storage cost. There is no new template syntax or guest entry.

To check custom drawing on x86-64 Linux with the same tools, run
`bash crates/inuit-abi/tests/guest/d14/run.sh` from the repository root.
The [waveform producer](../../crates/inuit-abi/tests/guest/d14/trace.in)
requests ten pixels per sample interval. The [test](../../crates/inuit-abi/tests/guest/d14/probe.rs)
checks that a single sample has no size, 13 samples take 120 × 80 pixels
and the layout caps 25 samples at 224 × 80. The producer writes all 25
commands in one call using that final size. The test saves the draw records and mask,
overwrites the scratch space, then replays the scene. A short buffer must
leave the previous frame intact. Linux and QEMU must agree byte for byte on
the scratch count, records, mask and pixels for each of two distinct frames.

The path sits in a button named `Invert waveform`. A tap on the visible
trace calls `trace-invert` in Inauguration. The next tap restores the original
samples. Neither the clipped corner nor the orange marker accepts a press.
The test checks the button's role, name and action in the registered tree.
On Apple Silicon the seven-node example used 3,497 bytes at registration
and 20,992 scene bytes per frame. Both frames matched the private prototype
and freestanding x86-64 replay across all 220,944 bytes.

### Scroll comparison

The [scroll comparison](../../crates/inuit-abi/tests/inauguration-scroll-guest.rs)
checks the host and guest against the same independent results: 144 translations,
672 rectangle and mask placements, and 271,440 boundaries in both directions.
It computes the nearest 128-row seam by Euclidean division so negative offsets
also check the painter's bit mask.

### The colours moved the same way

The colours of [`color.rs`](../../crates/inuit-core/src/color.rs) are written
again in [`inaug/scene/color.in`](../../inaug/scene/color.in), bound by
[`color.rs`](../../crates/inuit-inaug/src/color.rs) and compared with the Rust
by [`inauguration-color.rs`](../../crates/inuit-core/tests/inauguration-color.rs).

| Function in `inaug/scene/color.in` | Arguments | Returns |
| --- | --- | --- |
| `inuit-color-rgba` | `red`, `green`, `blue`, `alpha`, each from 0 to 255 | The colour `0xRRGGBBAA`. |
| `inuit-color-alpha` | `color` | Its alpha channel, from 0 to 255. |
| `inuit-color-field` | text colour, selection flag | Keeps RGB and floors alpha to half for a default placeholder or a quarter for a selection, with a minimum of one. The scene resolves the placeholder once per run. An explicit placeholder colour bypasses this rule. |
| `inuit-color-fade` | writable straight RGBA pixels, pixel count, text opacity from 0 to 255 | Pixel count. Multiplies each alpha by opacity and divides by 255, rounding to the nearest byte. RGB stays unchanged. |
| `inuit-color-blur-covered` | packed BGRA tile, width, height, radius, fixed-point scale | One BGRA pixel for the entire tile when both sides are at most radius + 1. Each horizontal window sees the same row and each vertical window the same column. After the first pair the tile is uniform. The next two pairs still round after each pass, counting transparent pixels outside the tile. |
| `inuit-color-svg-masks` | 256 writable 32-bit masks, bits of a double opacity from 0 to 1 | Writes one mask for each source alpha and returns 256. |
| `inuit-color-from-hex` | `text`, `len` | The colour the text names, or `-1` when it names none. |

`inuit-color-fade` handles two little-endian pixels in one word. The two
products fit in separate 32-bit halves. A final unpaired pixel uses byte
access. The colour test exercises all 65,536 alpha and opacity combinations
in each half and checks the odd pixel, RGB and surrounding bytes.

For straight SVG groups over clear black, the binding applies the masks on
little-endian surfaces of at least 16,384 pixels. Smaller surfaces use the
scalar Rust loop to avoid building the table. Each mask keeps RGB and replaces
alpha, except that a positive alpha scaled below 0.5 clears the whole pixel.
The comparison precedes adding 0.5 because the double just below 0.5 rounds
to one on addition. Already transparent pixels keep their original bytes.

`from_hex` reads `#rgb`, `#rgba`, `#rrggbb`, `#rrggbbaa` and `transparent` as
the Rust does. It reads each byte with `load8`, through a reader of its own,
`color-byte-at`, because the tests link the libraries into one program and the
editing has a `byte-at`.

The test compares 502,621 cases and finds no difference: every value of each
channel against the others at six settings, every text of up to four characters
from fifteen, every text made from a well-formed notation by replacing, removing
or inserting one character, `transparent` in every combination of capital and
small letters, and 100,000 texts from a fixed seed. Without the library the test
prints one line and passes.

### The working memory moved the same way

The arena of [`scratch.rs`](../../crates/inuit-core/src/scratch.rs) is written
again in [`inaug/data/scratch.in`](../../inaug/data/scratch.in), bound by
[`scratch.rs`](../../crates/inuit-inaug/src/scratch.rs) and compared with the
Rust by
[`inauguration-scratch.rs`](../../crates/inuit-core/tests/inauguration-scratch.rs).
The list that grows in an arena, `ScratchVec`, is a piece of its own, under
[The list that grows in an arena moved the same way](#the-list-that-grows-in-an-arena-moved-the-same-way).

An arena is three words in memory the caller lends: the address of the first
byte of the block, the address after its last byte, and the address of the
first byte not handed out yet.

| Function in `inaug/data/scratch.in` | Arguments | Returns |
| --- | --- | --- |
| `inuit-scratch-start` | `arena`, `base`, `len` | 0, after it has made the arena over the `len` bytes at `base`. |
| `inuit-scratch-used` | `arena` | The bytes handed out so far. |
| `inuit-scratch-remaining` | `arena` | The bytes still free. |
| `inuit-scratch-mark` | `arena` | A place to return to later, as the bytes handed out. |
| `inuit-scratch-reset-to` | `arena`, `mark` | 0, after it has freed what was handed out since `mark`, when `mark` is not ahead of what was handed out. |
| `inuit-scratch-alloc` | `arena`, `len`, `align`, `needed` | The address of `len` bytes aligned to `align`, or 0 when the arena has not the room. |

`inuit-scratch-alloc` follows `Scratch::alloc` on every path. An `align` that
is not a power of two, zero included, is refused with the largest number a word
can hold written through `needed`, which is `usize::MAX` on the side of Rust.
When the arena lacks the room, it writes through `needed` the bytes handed out,
the bytes skipped for the alignment and `len`, with each addition stopping at
the largest number a word can hold.

The test saves the native function table, then forces `Scratch` to use Rust
so the comparison cannot call the same allocator twice. Its 212,430 checks
include zero to 64 bytes of storage, invalid alignments, every order of
marks and 100,000 operations from a fixed seed. After allocating three
bytes, it also tests lengths around the sign bit and the largest unsigned
word. Crossing the sign bit still gives an exact size. Only a carry out of
the word saturates it. Without the library the test prints one line and passes.

### The strings of the JSON reader moved the same way

The reading of a string in [`json.rs`](../../crates/inuit-core/src/json.rs),
`Reader::string` and `hex4`, is written again in
[`inaug/data/json.in`](../../inaug/data/json.in), bound by
[`json.rs`](../../crates/inuit-inaug/src/json.rs) and compared with the Rust by
[`inauguration-json.rs`](../../crates/inuit-core/tests/inauguration-json.rs).
The rest of the reader waits for 32-bit floats, which its numbers need.

| Function in `inaug/data/json.in` | Arguments | Returns |
| --- | --- | --- |
| `inuit-json-string` | `source`, `len`, `at`, `arena`, `after`, `out` | 0 for a string, 1 for a fault of the document, 2 for a malformed string, 3 for an arena that is full. |

The function reads the string that opens at the byte `at` of the `len` bytes at
`source`, in an arena that `inaug/data/scratch.in` gives. The caller lends two words
at `out` and one at `after`.

- It returns 0 for a string: `out[0]` holds its address and `out[1]` its length
  in bytes, and `after[0]` is the position after its closing quote. A string
  with no escape is borrowed from the source.
- It returns 1 when the source is not JSON at the byte that `after[0]` names,
  as `JsonError::Syntax` does, and 2 when the string is malformed at the byte
  that `after[0]` names, as `JsonError::BadString` does. Nothing is written to
  `out`.
- It returns 3 when the arena has not the room: `out[0]` is 0, `out[1]` is the
  size the arena needed, and `after[0]` is the position after the closing
  quote.

A string with an escape is written to the arena as the Rust writes it. The
Rust keeps its bytes in a list that starts with a block of four bytes, takes a
block twice the size when the block is full and copies the bytes written so far
into it, and the old block stays used. After an escape the reader waits for
four ordinary bytes before scanning words again. This avoids testing the
same escape in overlapping words. It copies four bytes together only when they fit
in the current block. The arena holds the same bytes even when the
string turns out to be malformed after some bytes were written, and when the
arena runs out of room.

**How it is checked.** The host saves the linked function table before the
case generator selects Rust. Otherwise `json::parse` would call the same
native string reader on both sides. The address and password tests also
select Rust for the reference allocator. Each JSON document brings the reader
to one string and ends there: the string on its own, inside an array, inside two arrays, or as
the one key of an object. The blocks the reader took before it reached the
string are taken in the arena of the Inauguration first. When `parse` returns,
the arena holds what the reading of the string left, and its error is the error
of that string. Each string is read with every size of arena that matters: one
byte too small for each block its bytes need, exactly enough for each, and more.

The reader skips four bytes at a time until a word might contain a control
byte, a backslash or a quote. It checks that word one byte at a time so errors
identify the exact byte. After a backslash and the byte that follows it, the
reader waits for four ordinary bytes before scanning words again. It loads
only whole words inside the input and still validates the complete UTF-8 string.

On an M5 Pro, reading all 39 keys and string values in the previous companion
context took 1.16 µs of thread CPU
time, down from 1.82 µs at `c91e3b17`. Each of ten alternating rounds read
the strings 30,000 times at their original offsets and checked each borrowed
address, length and closing position. The timer included UTF-8 validation
but excluded finding the opening quotes, object parsing and rendering.
Two-byte strings in isolation slowed from 16.1 to 18.7 ns.

Resuming the word scan after escapes cut median Mac thread CPU time for a
51,202-byte quoted string with 1,024 escaped newlines from 418 to 158 µs
against `93fab361`. Eight alternating rounds each decoded it 64 times,
checking the closing offset and length each time and the result bytes after
each round. A string of 512 escaped newlines took 5.89 instead of 6.67 µs.
The ranges for repeated Unicode escapes overlapped. The guest image grew
by 384 bytes.

The test compares 1,301,761 cases and finds no difference. An escaped string
fills a 32-byte block exactly, then adds up to four bytes with and without
room to grow. The check includes the byte after the block. Every byte is tried
on its own, in a document and inside a string, and after a backslash. Two bytes
are tried from every lead byte of UTF-8 that matters, and three and four bytes
at every edge of UTF-8, well formed and not. Every character that `\u` can
name is tried, all 65,536, alone and before a low surrogate; every high and low
half is tried with everything that may follow it; and every text of up to four
bytes from eight is tried inside a string. Strings of every length around each
size of block are tried, and 60,000 strings from a fixed seed. Each possible
byte also appears in each of the four positions after a 32-byte prefix,
with and without trailing input. Each case demands the same
code, the same byte that the result names, every byte of the string, the same
place for the string and the same bytes in the whole arena afterwards. Without
the library the test prints one line and passes.

**In the code of the guest.** The same code is compared again as the compiler
writes it for `x86_64-unknown-none`, in
[`inauguration-json-guest.rs`](../../crates/inuit-abi/tests/inauguration-json-guest.rs).
It uses the harness under
[The entry of the guest moved too](#the-entry-of-the-guest-moved-too), which
reads a case of this piece in its kind 7: the document, the bytes of the
arena before the call, the blocks to take first, and what the Rust gave. The
guest's object includes the arena through `json.in` → `list.in` → `scratch.in`.
The harness uses those functions to set up the arena. One case in sixteen
is read, which keeps the file of cases small: 81,361 cases, with no difference
in the code, in the place of the string, in the byte the result names, in the
bytes handed out or in any byte of the arena.

Both tests draw their cases and the answer of the Rust from one module,
[`json_string.rs`](../../crates/inuit-core/tests/common/json_string.rs), so
they cannot drift apart. Without the compiler `in`, or on a machine that cannot
run a program of x86_64, the test of the guest prints one line and passes.

The JSON reader and the raw edit entry call `inuit_valid_utf8`, a single
[binding to `core::str::from_utf8`](../../crates/inuit-inaug/utf8.rs). After
validation the editor uses `floor_char_boundary` and `ceil_char_boundary`.
Password masking counts UTF-16 units with `encode_utf16` without allocating a
second string. The `.in` code decides where to put the caret and how many
bullets to draw. Native copies use `memcpy` for disjoint spans and `memmove`
for list items and address pieces. The guest links the compiler builtins for
these calls, so it needs neither libc nor an allocator.

```sh
cargo test -p inuit-core --test inauguration-json -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-json-guest -j 2 -- --nocapture
```

### The names of the keys moved the same way

A program on a phone reports a key by its name, as in `{"key":"cmd+a"}`. The
two tables of names in [`keys.rs`](../../crates/inuit-abi/src/keys.rs), the
first part of `inuit_key`, are written again in [`inaug/input/keys.in`](../../inaug/input/keys.in), bound by
[`keys.rs`](../../crates/inuit-inaug/src/keys.rs) and compared with the Rust by
[`inauguration-key-names.rs`](../../crates/inuit-abi/tests/inauguration-key-names.rs).
`inuit_key` validates the key and commit before calling `inuit-key-phase` for
modifiers, releases and events with a live capture. Rust drops stale field IDs
and combines physical and logical Escape. Ordinary downs and repeats without
capture go straight to routing.
Only a capture for the focused field survives. Modifiers and releases leave it
armed. A captured repeat suppresses text without consuming the capture. A down
consumes it, cancelling on either physical or logical Escape. Rust formats the
result. `inuit-key-route` chooses a visual row move,
a newline or a chord to report. A reported chord can still edit the field:
`inuit-key-input` accepts committed text from AltGr even when the keyboard
also reports Control. It handles printable keys without shortcuts directly
and returns both directions for horizontal arrows in one call. Meta+arrows
still move to logical endpoints. Rust validates buffers, walks rows and reads
the field direction only when the edit has an alternative. For Delete and
Backspace, Inauguration asks Rust to snap both ends of a nonempty selection
before calling `inuit_edit`, so a selection that collapses
deletes a neighbouring grapheme. Key edits use the same `inuit-edit-entry`
and Rust fallback as direct edits. The [dispatch comparison](../../crates/inuit-abi/tests/inauguration-key-edit.rs)
checks every modifier combination with and without committed text.

| Function in `inaug/input/keys.in` | Arguments | Returns |
| --- | --- | --- |
| `inuit-key-place` | `code`, `out`, `room` | The length of the name of the key with a usage code `code` of a keyboard, or 0 when it has none. |
| `inuit-key-modifier` | `code`, `out`, `room` | The length of the name of the key with the usage code `code` when it modifies others, or 0. |
| `inuit-key-phase` | `phase`, `modifier`, `escape` | 0 to ignore, 1 to report a modifier, 2 to suppress text, 3 to capture, 4 to cancel. |
| `inuit-key-route` | `code`, `modifiers`, `screen`, `focused` | 0 to continue, 1 for vertical movement, 2 for newline, or 3 plus the modifiers to report. |
| `inuit-key-input` | `code`, `modifiers`, `letter-a`, `committed`, `newline` | The low byte is the edit. Bit 8 suppresses text, bit 9 requests selection snapping, and bits 16–23 give the RTL edit or zero for no change. A successful insert also suppresses duplicate text. |
| `inuit-key-edit` | `code`, `modifiers`, `letter-a`, `insert` | An `inuit_edit` operation, or 0 for a key that does not edit. |

The Rust gives each name as text that lives as long as the program runs. A
library of Inauguration cannot hold such text for the Mac, for the last reason
under [What Inauguration could not do](#what-inauguration-could-not-do). So each
function takes the code and memory the caller lends. It writes the name to
`out` when `room` is at least its length, which is never more than ten bytes,
and returns the length. A caller that lends ten bytes always receives the name.
Nothing else is written.

In the file each name is a constant of the code: one or two words of eight
bytes, with the first byte in the lowest eight bits, and a length that follows
from the highest byte that is not zero.

**How it is checked.** The test compares 231,832 cases and finds no difference:
every code of two bytes, for both functions; every room from none to more than
the longest name, for names of every length and for codes without a name;
codes above two bytes around the edges of the larger words; and 50,000 codes
from a fixed seed with a room from none to eleven. Each case demands the same
length, the same bytes in the name and the same bytes in all that the caller
lent, so nothing is written beyond the name. Without the library the test prints
one line and passes. The cases and the names the Rust gives are in
[`key_names.rs`](../../crates/inuit-abi/tests/common/key_names.rs), which the
test of the guest reads too.

**In the code of the guest.** The same names are compared again as the compiler
writes them for `x86_64-unknown-none`, in
[`inauguration-key-names-guest.rs`](../../crates/inuit-abi/tests/inauguration-key-names-guest.rs).
It uses the harness under [The entry of the guest moved too](#the-entry-of-the-guest-moved-too),
which reads a case of this piece in its kind 8: the function, the code, the
room and what the caller lent must hold afterwards. All 231,832 cases run with
no difference in the length or in any of the 24 bytes each case lends. The
object has no data and no relocation, because the names are constants of the
code, so the harness loads it as it loads the others.

```sh
cargo test -p inuit-abi --test inauguration-key-names -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-key-names-guest -j 2 -- --nocapture
```

### The steps of a binding moved the same way

A binding is a path such as `item.rows[0].label`. It is read in steps split by
dots, and a step is a name, a name with a position in brackets, or a position on
its own after a dot, as in `items.0`. `parse_step` and `is_path` of
[`lower.rs`](../../crates/inuit-core/src/lower.rs), with the two functions they
are made of, `numeric_step` and `is_name`, are written again in
[`inaug/data/binding.in`](../../inaug/data/binding.in), bound by
[`binding.rs`](../../crates/inuit-inaug/src/binding.rs) and compared with the
Rust by [`inauguration-binding.rs`](../../crates/inuit-core/tests/inauguration-binding.rs).
The native reader checks the letters, digits and underscores of a name as
it looks for the opening bracket. A leading digit starts a position instead.
The path check stops at the first invalid step. When the library is linked,
the host and guest use its decision even for a rejected step. Only builds
without the library and explicit Rust comparisons use the Rust parser.

| Function in `inaug/data/binding.in` | Arguments | Returns |
| --- | --- | --- |
| `inuit-binding-parse-step` | `text`, `len`, `name-len`, `position` | 0 when the step is not an address, 1 for a name, 2 for a name with a position in brackets, 3 for a position on its own. |
| `inuit-binding-is-path` | `text`, `len` | 1 when the text is a plain path, and 0 otherwise. |
| `inuit-binding-list-source` | Trimmed UTF-8 `text`, `len`, six bytes of `iter()` | Length of the model expression before trailing iterator calls. C `memcmp` checks the method and Rust core trims whitespace around the dot. |
| `inuit-binding-loop` | Trimmed UTF-8 `text`, `len`, bytes of `iter()`, `enumerate()` and `unwrap_or_default()`, writable `pairs` | Length before the trailing chain of position-preserving calls on an array. Only `enumerate()` adds a generated pair around the value. |
| `inuit-binding-values` | UTF-8 `text`, `len`, number of remaining pairs | Byte count through the last required value selector, before the next dot. Each selector must be decimal one, including `01`. Returns the maximum word for a generated index, a missing selector or any other step. |
| `inuit-binding-hole` | UTF-8 `text`, `len`, writable `end` | Byte offset of the first `{`, or `len` without writing if absent. Writes the next `}` offset, or `len` for an unclosed expression. |
| `inuit-binding-prefix` | Two byte spans | Number of equal leading bytes, up to the shorter length. |
| `inuit-binding-candidate` | Valid JSON object bytes, length, first differing byte | 0 if out of range or a bounded scan rules out a plain string value. 1 means the host must check. The offset can fall inside a scalar or on the closing quote. |
| `inuit-binding-replacement` | Old suffix starting at the closing quote, new bytes starting at the string body | Length of the unescaped body if the suffix matches, or 0 for a full read. |
| `inuit-binding-rebind` | Old and new documents, host offset pairs and count | 1 after updating all uses of a changed string, or 0 without writes. |
| `inuit-binding-has-key` | Compact JSON, offset pairs and count | 1 if a displayed string is an `id` or `key` value, otherwise 0. |
| `inuit-binding-edit` | Same arguments as `inuit-binding-rebind` | One-based index of the first use, negative for a key, or 0 on a miss without writes. |

The live host keeps row scopes only when it displays a key. A direct edit
invalidates every use of the changed offset and its ancestors, starting at
the first use. Only a key edit rebuilds reader identities. An identical
redraw skips both scans. Without the native binding the host reads the full
document.

Each span is a pointer and a length in bytes. The previous document and
paths must already be UTF-8. Inauguration checks the new string body with
[Rust's UTF-8 validator](../../crates/inuit-inaug/utf8.rs) before accepting
a cache hit or moving any offsets. A malformed replacement leaves even
repeated bindings untouched. The guest falls back to the full JSON reader
to report the error. Neither path needs scratch for the validation.

For action templates, Inauguration searches the remaining text for each
delimiter through [Rust core's byte iterator](../../crates/inuit-inaug/utf8.rs).
ASCII delimiters cannot split a UTF-8 character. The [guest harness](../../crates/inuit-abi/tests/guest/harness.c)
checks every subspan of a handler with embedded zero, adjacent expressions
and an unmatched opening brace after relocating the code.

The prefix scan finds the exact offset of the first change. For the suffix,
only equality matters. Inauguration calls `memcmp` directly after checking
that both spans contain the full tail. It reads only the low 32 bits of the
C `int` result. The host supplies the C library and the freestanding guest
links the implementation from compiler-builtins.

The [guest test](../../crates/inuit-abi/tests/guest/harness.c) checks equal
tails and a change in either direction at the last byte for lengths 1 to 257,
including embedded zeros. In ten alternating M5 Pro runs against `753ac785`,
checking an 11-byte plain replacement and an equal 4,096-byte tail took a
median 299 ns instead of 1,896 ns. The old tail started at 16 different byte
alignments. This measures `inuit-binding-replacement` alone, excluding the
prefix scan, layout and paint.

For late edits the prefix scan skips equal 512-byte blocks with `memcmp`.
The first unequal block still needs the word and byte scans because the C
result gives no position. The guest checks every offset from 0 through 1,024
with a changed byte and with each input cut short at that offset.

On the M5 Pro, changing `hello world` to `Hello world` in row 279 of 320
(counting from zero) took 2.43 µs of thread CPU time in `inuit-binding-rebind`,
down from 6.20 µs with only the suffix change (`c9252332`). Row 0 stayed
within noise at 0.69 versus 0.70 µs. These are medians of ten alternating
runs of 2,000 calls per row. Each compact JSON row held its numeric `id`,
`label` and `selected: false`, with one offset pair per label. Each call
had to accept the replacement. No rendering ran inside the timer.

For the three kinds of address, `inuit-binding-parse-step` writes
the length of the name through `name-len`: the name starts at the first byte of
the step and is empty for a position on its own. For a name with a position, and
for a position on its own, it writes the position through `position`. When the
step is not an address it writes nothing. `inuit-binding-is-path` calls
[Rust core](../../crates/inuit-inaug/utf8.rs) for the byte boundaries after
`trim_start` and `trim_end`, then finds each dot with the same byte search
as the action reader. Inauguration rejects empty paths, trailing dots and
any step that is not an address. A position must fit the target's `usize`. Before each
digit the reader checks whether the prefix exceeds `usize::MAX / 10`. At
that limit the final digit can be at most five on both 32- and 64-bit targets.

**How it is checked.** Both functions take any text, so the test draws every
text it can from small alphabets. It compares 374,196 cases and finds no
difference:

- every text of up to five pieces from ten, and of up to four pieces from
  eighteen: letters, digits, an underscore, a dot, both brackets, whitespace of
  one, two and three bytes, characters of two, three and four bytes, and a byte
  that is zero;
- every character of ASCII on its own, before and after a letter, inside a
  name, inside brackets and around a dot;
- every character that the Rust treats as whitespace, which the test asks the
  Rust for, on its own, around a name and a path, inside a step and inside
  brackets;
- positions around the 32- and 64-bit limits, alone and in the thirteen
  other places a step can hold one;
- names and paths from one byte to a thousand, and a path of a thousand steps;
- 150,000 texts from a fixed seed.

Each case demands the same kind of address, the same length of name, the same
position and the same answer about the path. It also demands that a word stays
as the caller left it when the Rust gives no position, as for a step that is not
an address. The comparison found two faults in the first writing of the port: a
step such as `[0]` left a position written although it is no address, and a
position of twenty-one digits passed as one that fits a word. Without the
library the test prints one line and passes.

**In the code of the guest.** The same two functions are compared again as the
compiler writes them for `x86_64-unknown-none`, in
[`inauguration-binding-guest.rs`](../../crates/inuit-abi/tests/inauguration-binding-guest.rs).
It uses the harness under
[The entry of the guest moved too](#the-entry-of-the-guest-moved-too), which
reads a case of this piece in its kind 9: the text, the kind of its step, the
length of its name, its position and whether it is a plain path. All 374,196
cases run with no difference. The object has no data and no relocation, so the
harness loads it as it loads the others.

```sh
cargo test -p inuit-core --test inauguration-binding -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-binding-guest -j 2 -- --nocapture
```

### The addresses of the items of a list moved the same way

A binding such as `rows.1` names an item of a list, and a node that has no
name of its own takes one from the loop that reads it, as `rows[1].#0` does.
Four functions of [`lower.rs`](../../crates/inuit-core/src/lower.rs) write these
addresses: `decimal`, `concat`, `item_address` and `unnamed`. They are written
again in [`inaug/data/address.in`](../../inaug/data/address.in), bound by
[`address.rs`](../../crates/inuit-inaug/src/address.rs) and compared with the
Rust by [`inauguration-address.rs`](../../crates/inuit-core/tests/inauguration-address.rs).

| Function in `inaug/data/address.in` | Arguments | What it writes |
| --- | --- | --- |
| `inuit-address-decimal` | `arena`, `value`, `out` | The value as text. |
| `inuit-address-concat` | `arena`, `parts`, `count`, `out` | The `count` pieces of text at `parts`, each given by its address and its length, joined into one. |
| `inuit-address-item` | `arena`, `list`, `len`, `position`, `out` | Where the item at a position of a list lies: the list and the position in brackets, or after a dot when the last step of the list holds brackets or is a position, as `rows[0].1` is. |
| `inuit-address-unnamed` | `arena`, `index`, `turned`, `list`, `len`, `position`, `alone`, `out` | The name of a node without one: a hash and its index outside a loop; in a loop the item of the loop, and unless the node is the only child of the body, a dot, a hash and its index in the body. |

Each function writes its text to an arena and returns 0 with the address of the
text in `out[0]` and its length in `out[1]`. When the arena has not the room it
returns 3, with 0 in `out[0]` and the size the arena needed in `out[1]`. The
arena then holds the same bytes as it holds after the Rust, on every path: what
the Rust wrote before it found the arena too small is written too.

`inuit-address-concat` checks the combined length before reading the source
bytes. A join larger than `isize::MAX` cannot fit the arena. If the required
size including earlier allocations exceeds one unsigned word, both readers
report `usize::MAX` and leave the arena unchanged.

The file takes bytes from the arena with a function of its own and does not
import `inaug/data/scratch.in`. Two libraries cannot both hold the functions of one
file: the tests link them into one program, and when this file imported the
arena the linker found each of its functions twice, once in the library of the
strings of JSON and once here.

Only the first division can start with an index above `isize::MAX`. In that
case the writer shifts right once, clears the sign bit and divides by five.
Subtracting ten times the quotient from the index gives the last digit.
The quotient fits in a signed word. The writer counts the remaining digits
in groups of four and emits pairs from the right. For each pair from 0 to
99, multiplying by 205 and shifting right 11 places gives its tens digit.
One suffix writer then supplies the punctuation for `rows[1]`, `rows[1].2`,
`#0` and `rows[1].#0`.

For a floating-point value, labels and actions reuse this writer when its
magnitude is a whole number that fits an unsigned native word and is at
most 2⁵³. For negative values the reader
stages up to 16 digits on the stack, then joins the minus and digits in one
arena allocation. `-0` needs two bytes and `-12345` needs six. A short
arena keeps its original position and reports the full length including
the sign. Larger floating-point values keep the shortest decimal formatter.
For a wide model integer the reader copies the original digits instead. See
[`a_number_that_does_not_fit_reports_the_room_it_needed`](../../crates/inuit-core/src/lower.rs).

**How it is checked.** The test compares 334,656 cases and finds no difference:

- every number up to 20,000, and the edges of the word: around every power of
  ten, on both sides of the top bit of 32 bits and of 64 bits, around the
  largest word, and 20,000 numbers from a fixed seed over the whole range;
- every list of up to three pieces from eight that are empty, of one byte, of
  two bytes, not ASCII and long, for `concat`;
- every name of a list of up to three pieces from eight, with positions at the
  edges, for `item_address`;
- nodes outside a loop by every index at the edges of 32 bits, and nodes in a
  loop by the list, the position of the item, whether the node is alone in the
  body and its index there.

Each call is made in an arena that starts empty and in one where bytes were
handed out first, and with one byte too little room for its text, with exactly
enough and with two bytes to spare. Each case demands the same code, the same
place and length for the text or the same size needed, the same bytes handed
out and the same bytes in the whole arena afterwards. Without the library the
test prints one line and passes. The cases and what the Rust gives for each are
in [`addresses.rs`](../../crates/inuit-core/tests/common/addresses.rs), which
the test of the guest reads too.

**In the code of the guest.** The same four functions are compared again as
the compiler writes them for `x86_64-unknown-none`, in
[`inauguration-address-guest.rs`](../../crates/inuit-abi/tests/inauguration-address-guest.rs).
It uses the harness under
[The entry of the guest moved too](#the-entry-of-the-guest-moved-too), which
reads a case of this piece in its kind 10: the call, the bytes handed out before
it, the size of the arena, what the text must be and what the arena must hold
afterwards. Since this library imports nothing, the harness sets the three words
of the arena up itself. All 334,656 cases run with no difference. The object has
no data and no relocation.

```sh
cargo test -p inuit-core --test inauguration-address -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-address-guest -j 2 -- --nocapture
```

### The hidden text of a field moved the same way

A field that hides its text, as one for a password does, draws one bullet for
each unit of the text in the way a keyboard counts it, which is UTF-16: a
character of one, two or three bytes is one unit, and a character of four bytes
is two. The caret is placed among the bullets so that it is drawn where it
stands in the text itself. `hidden_text` and `caret_in_hidden` of
[`lower.rs`](../../crates/inuit-core/src/lower.rs) are written again in
[`inaug/input/mask.in`](../../inaug/input/mask.in), bound by
[`mask.rs`](../../crates/inuit-inaug/src/mask.rs) and compared with the Rust by
[`inauguration-mask.rs`](../../crates/inuit-core/tests/inauguration-mask.rs).

| Function in `inaug/input/mask.in` | Arguments | Returns |
| --- | --- | --- |
| `inuit-mask-text` | `arena`, `text`, `len`, `out` | 0 with the address of the bullets in `out[0]` and their length in `out[1]`, or 3 with 0 and the size the arena needed. |
| `inuit-mask-source` | `text`, `len`, `units` | Source byte at a keyboard offset. A split surrogate rounds down and a position beyond the text returns `len`. |
| `inuit-mask-caret` | `text`, `len`, `caret`, `anchor`, `marked`, `start`, `end`, `out` | 0, after writing the new caret and anchor to `out[0]` and `out[1]`, and, when `marked` is not 0, the new range to `out[2]` and `out[3]`. |

For a keyboard offset, Inauguration consumes complete UTF-8 prefixes no
longer in bytes than the remaining unit count. Such a prefix cannot overshoot.
The Rust core binding counts leading bytes and adds one for each four-byte
scalar, even when the scalar crosses a 64-byte block. Inauguration walks the
last three units or fewer one scalar at a time.

Each bullet is U+2022, of three bytes. Inauguration counts UTF-16 units once
through `inuit_utf16_len` and reserves the exact output length. It writes
one bullet and uses `memcpy` to repeat a completed prefix into disjoint space.
The Rust fallback writes each bullet separately. Neither consumes scratch on
failure. `a😀文` needs 12 bytes instead of 28. A position in the text lies
among the bullets at three bytes for each unit before it. A collapsed
selection counts the prefix once for both ends. The start and end of the
text are already UTF-8 boundaries. A position that does not start a character inside the text, or that
lies beyond the text, takes the whole text.

**How it is checked.** The test compares 443,261 cases and finds no difference:

- every text of up to four pieces from six: characters of one, two, three and
  four bytes, a space and a mark that follows a letter;
- one piece repeated up to forty-five times, in five ways;
- 10,000 texts from a fixed seed, of up to thirteen pieces.

The arenas include zero capacity, one byte short, exact capacity, two spare
bytes and the previous growing buffer's boundaries. Each case demands the
same code, the same place and length for the text or the same size needed, the
same bytes handed out and the same bytes in the whole arena afterwards. A caret,
an anchor and a range that an input method is composing are placed at every
byte of the short texts and of the repeated ones, inside characters and beyond
the text, and at two places in each text from the seed. Each case demands the
same four positions, and that the two words of a range stay as the caller left
them when there is none. The largest positions a word can hold are tried too, on
both sides of its top bit and at its end, as a caret, as an anchor and as either
end of a composed range: the Rust takes the whole text for each of them, and the
first writing of the port compared them as numbers with a sign and read outside
the text. Without the library the test prints one line and passes. The cases and what the Rust gives for each are in
[`hidden.rs`](../../crates/inuit-core/tests/common/hidden.rs), which the test of
the guest reads too.

**In the code of the guest.** The same two functions are compared again as the
compiler writes them for `x86_64-unknown-none`, in
[`inauguration-mask-guest.rs`](../../crates/inuit-abi/tests/inauguration-mask-guest.rs).
It uses the harness under
[The entry of the guest moved too](#the-entry-of-the-guest-moved-too), which
reads a case of this piece in its kind 11: the text, the size of the arena and
what it must hold afterwards, or the caret, the anchor and the range to place.
The harness initializes the three arena words. All 443,261 cases matched
on the Mac and under QEMU.

```sh
cargo test -p inuit-core --test inauguration-mask -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-mask-guest -j 2 -- --nocapture
```

### The list that grows in an arena moved the same way

A reader keeps the items of a list in a list that grows while it reads them.
`ScratchVec` of [`scratch.rs`](../../crates/inuit-core/src/scratch.rs) is written
again in [`inaug/data/list.in`](../../inaug/data/list.in), bound by
[`list.rs`](../../crates/inuit-inaug/src/list.rs) and compared with the Rust by
[`inauguration-list.rs`](../../crates/inuit-core/tests/inauguration-list.rs).

A list is five words in memory the caller lends:

- the address of its block of items in the arena;
- how many items the block has room for;
- how many items the list holds;
- the size of one item in bytes;
- the alignment of one item.

| Function in `inaug/data/list.in` | Arguments | Returns |
| --- | --- | --- |
| `inuit-list-open` | `arena`, `list`, `count`, `size`, `align`, `needed` | 0 after it has opened a list with room for `count` items, or 3. |
| `inuit-list-push` | `arena`, `list`, `value`, `needed` | 0 after it has appended the item whose bytes are at `value`, or 3. |

Each returns 3 when the arena has not the room, with the size it needed through
`needed`, as `Full` gives it in the Rust. A size that does not fit a word needs
the largest size there is. A list that was not opened has nothing written to its
words, and a push that failed leaves the list as it was.

Escaped JSON strings and typed lists share `inuit-scratch-alloc` in one
library. Each caller copies its own bytes after allocation succeeds. In a
QEMU comparison against `7cdeddd`, moving the copy into a shared growth
function increased the stack touched by a growing list push from 640 to
848 bytes. Sharing only the allocator avoids that extra call.

When the block is full, the list takes a block twice the size from the arena,
one item for an empty list, and copies its items into it. The old block stays
used. So the arena holds the same bytes as after the Rust, and the block of the
list lies at the same place.

**How it is checked.** The Rust list is asked to do what the plan of a case
says, step by step, and each step is given to the port to repeat in an arena of
the same size. The reference list uses the Rust allocator even when the
native library is linked. The test compares 48,473 steps:

- items of twelve kinds: of one, two, four, eight, sixteen and thirty-two
  bytes; of three, ten and twenty-four bytes, which are not a power of two; an
  item of no bytes; and an item aligned to thirty-two bytes;
- lists opened with room for no item to eight, and up to seventeen items pushed
  into them, so that every block from one item to thirty-two is taken;
- arenas with exactly enough room for every block, and with one byte too little
  for each block a list takes;
- bytes handed out before the list is opened, so that its first block does not
  start on the alignment of its items;
- the largest capacities a word can hold and both sides of the byte limit
  for each item size greater than one;
- 4,000 lists from a fixed seed, in arenas of every size around what they need.

After every step the port must give the same code and the same size needed, its
five words must hold the same block, room, number of items, size and
alignment, and the same bytes must be handed out with the arena holding the same
bytes. The comparison found one fault in the first writing of the port: a
capacity near the largest word was checked by a division, which has a sign, so
a size that had wrapped passed as one that fits. It is now checked by
multiplying the halves of the two numbers.

The room a list needs depends on where the arena starts, since an item must be
aligned. So the arena is cut from a block aligned to 64 bytes on every side:
an allocator promises no such alignment, and a block lent by one gave a
different answer for an item aligned to thirty-two bytes.

The Rust copies only the fields of an item and leaves any padding between them
as it was, so the items compared have no padding. Without the library the test
prints one line and passes. The cases and what the Rust gives for each step are
in [`lists.rs`](../../crates/inuit-core/tests/common/lists.rs), which the test
of the guest reads too.

**In the code of the guest.** The same steps are replayed again as the compiler
writes them for `x86_64-unknown-none`, in
[`inauguration-list-guest.rs`](../../crates/inuit-abi/tests/inauguration-list-guest.rs).
It uses the harness under
[The entry of the guest moved too](#the-entry-of-the-guest-moved-too), which
reads a case of this piece in its kind 12: the step, the item pushed, the arena
and what must hold afterwards. The harness sets the three words of the arena up
itself over a block aligned to 64 bytes. All 48,473 steps run with no
difference.

```sh
cargo test -p inuit-core --test inauguration-list -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-list-guest -j 2 -- --nocapture
```

### The arithmetic of a number of JSON moved, in software

The reader of JSON in [`json.rs`](../../crates/inuit-core/src/json.rs) turns the
digits of a number into a float of 64 bits. It keeps the first nineteen digits
as a whole number, makes a float of it, and multiplies or divides that by ten
for each digit after them and for the power of ten the number names. Inauguration
has no arithmetic for numbers with a fraction that a guest without vector
registers can run. So the three operations the reader needs are written in
Inauguration on the bits of the number, with whole numbers only, in
[`inaug/data/float.in`](../../inaug/data/float.in), bound by
[`float.rs`](../../crates/inuit-inaug/src/float.rs) and compared with the Rust
by [`inauguration-float.rs`](../../crates/inuit-core/tests/inauguration-float.rs).
The reader itself stays Rust until the rest of it can move.

| Function in `inaug/data/float.in` | Arguments | Returns |
| --- | --- | --- |
| `inuit-float-from-word` | `word` | The bits of the number of 64 bits nearest to the whole number `word`. |
| `inuit-float-times-ten` | `bits` | The bits of ten times the number. |
| `inuit-float-over-ten` | `bits` | The bits of a tenth of the number. |
| `inuit-float-lives` | `bits` | 1 when the number is finite, and 0 when it is too large for its exponent or is not a number. |

Every argument and result is the bits of a number as one integer of 64 bits.
Each operation rounds to the nearest value and, halfway between two, to the one
whose last bit is 0, as IEEE 754 says and as the arithmetic of the Rust does on
this machine. A number that is not a number comes back with its bit that marks
it quiet set and its other bits as they were. The file needs no memory, no data
and nothing lent: it reads and writes nothing but its arguments and results.

A number is the product of a whole number of 53 bits and a power of two. To
multiply by ten, the whole number is multiplied by ten and the product is
rounded to 53 bits. To divide by ten, the whole number is divided by ten and
what remains is followed for 64 bits, which is enough to round the quotient to
53 bits. A result smaller than the smallest number with a leading one is
rounded to the step of the subnormal numbers.

To locate the leading bit, `float-top` handles the sign bit and small words
directly, then halves the search range at each step. With the lean x86_64
guest compiler at `f65ca486`, converting `u64::MAX` took 268 instructions
instead of 2,153. Multiplying 1.0 by ten took 470 instead of 1,982. The
object's code grew by 619 bytes. These are instruction counts, not timings.

**How it is checked.** The Rust's own arithmetic is the measure: each function
is called on the same bits and every bit of each result must be the same. The
test compares 10,382,045 calls and finds no difference:

- every exponent from 0 to 2047 with significands at their edges and from a
  fixed seed, on both sides of zero: the smallest and the largest subnormal
  numbers, the smallest and the largest with a leading one, the two infinities,
  and numbers that are not numbers, quiet and not;
- the neighbours of every power of ten from 10^-330 to 10^308, and of nine
  times each, as the reader of JSON reaches them;
- every whole number up to 65,536, the neighbours of every power of two, and the
  values that lie halfway between two floats with their neighbours;
- 2,000 chains of up to four hundred multiplications and divisions by ten, as
  the reader makes them, which overflow to an infinity, pass through the
  subnormal numbers and underflow to nothing;
- 4,000,000 patterns of bits from the seed for each of the multiplication and
  the division, 1,000,000 whole numbers and 100,000 patterns for whether a
  number is finite.

The comparison found five faults in the first writing of the port, one after
another: a hang on a number with its top bit set, a power of two with the wrong
sign, the wrong count of bits to drop for a subnormal result, an exponent that
overflowed past its largest value instead of giving an infinity, and an infinity
taken for a number that is not a number. Without the library the test prints one
line and passes. The cases are in
[`floats.rs`](../../crates/inuit-core/tests/common/floats.rs), which the test of
the guest reads too.

**In the code of the guest.** The same arithmetic is compared again as the
compiler writes it for `x86_64-unknown-none`, in
[`inauguration-float-guest.rs`](../../crates/inuit-abi/tests/inauguration-float-guest.rs).
The guest has no instruction for a float that this code could use, so these are
whole numbers there too. The harness reads in its kind 13 one case in thirty of
those the Mac test reads, 346,069 calls, and finds no difference in any bit of
any result, the numbers that are not numbers included. The object has no data
and no relocation.

```sh
cargo test -p inuit-core --test inauguration-float -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-float-guest -j 2 -- --nocapture
```

### The arithmetic of rectangles and of rounding moved too, on a newer compiler

A rectangle in [`math.rs`](../../crates/inuit-core/src/math.rs) is four numbers
of 32 bits: the top left corner and the size. The functions of that file,
`clamp`, `floor`, `ceil`, `round` and `sqrt`, and what a rectangle does with
its edges, with a point and with another rectangle, are written again in
[`inaug/scene/math.in`](../../inaug/scene/math.in), bound by
[`math.rs`](../../crates/inuit-inaug/src/math.rs) and compared with the Rust by
[`inauguration-math.rs`](../../crates/inuit-core/tests/inauguration-math.rs).

These functions use `f32`. Inauguration `0.9.322` cannot compile them.
In automatic mode `inuit-inaug` reports skipped libraries and uses Rust for
the missing calls. With `INUIT_INAUGURATION=required` a missing library fails
the build. The freestanding guest computes these numbers in software.

The functions are written as the Rust writes them, with numbers of the type
`f32` going in and coming out. Each function has a second one beside it, whose
name ends in `-bits`: it takes the 32 bits of each number as an integer and
gives the 32 bits of each result as an integer. Rust calls those, in the tests
on this Mac and wherever Inuit draws through them, and so does the harness of
the guest, because both pass whole numbers alone. So no binding depends on the
way a compiler passes a number of 32 bits through C: it needs only the type
`f32`. The revision `cdfa540f` was the first to pass such a number to and from
C in a register of floats, and nothing calls those functions any more. A
rectangle comes out in four words of eight bytes.

| Function in `inaug/scene/math.in` | Takes | Gives |
| --- | --- | --- |
| `inuit-math-clamp` | a value, a lower and a higher bound | The value between the two bounds. A NaN comes back as it is. |
| `inuit-math-floor` | a value | The largest whole number not greater than it. |
| `inuit-math-ceil` | a value | The smallest whole number not less than it. |
| `inuit-math-round` | a value | The nearest whole number. Halfway cases go away from zero. |
| `inuit-math-snap-bits` | device edge and scale as `f32` bits | Round the edge in logical points, then return device coordinates as bits. |
| `inuit-math-device` | a rectangle and its parent's measured and placed origins | Add rounded local offsets to the placed parent. Subtract rounded absolute edges to get each size. |
| `inuit-math-sqrt` | a value | The square root, and zero for a value that is not above zero. |
| `inuit-math-right`, `inuit-math-bottom` | a corner and a size | The edge on the right, and the edge at the bottom. |
| `inuit-math-is-empty` | a size | 1 when the rectangle has no area, and 0. |
| `inuit-math-contains` | a corner, a size and a point | 1 when the point is inside the rectangle, and 0. |
| `inuit-math-intersect` | two rectangles | 1 and the part they share in four words, or 0 and nothing written. |
| `inuit-math-inflated` | a rectangle and two amounts | The rectangle grown by the amounts on every side, in four words. |

`floor`, `ceil` and `round` leave magnitudes of 2²³ and above alone. Every
finite `f32` in that range is already whole and some exceed the `i32` range.
`round` compares the fraction directly with 0.5. Adding 0.5 first would
turn the value just below a half (`0x3effffff`) into one.

**How it is checked.** The Mac host matched 15,719,616 calls through C.
For 42 rounding cases, both implementations must match explicit answers
around half a pixel and at large magnitudes, with both signs. The remaining
calls compare the result bits with Rust. The 192 device projections include negative offsets,
half-pixel ties and their adjacent `f32` values. The other cases cover:

- twenty-eight numbers at the edges: zero of both signs, one, a half, a tenth,
  the numbers around which rounding to a whole number or to 32 bits changes
  its mind, the smallest and the largest numbers, the two infinities and
  numbers that are not numbers. Every function is asked with each of them, and
  with each pair of them and each triple where it takes more than one;
- every pair of places in a call that takes six or eight numbers, with the
  other places as they are in a rectangle the size of a unit;
- about fifteen million patterns of bits from a fixed seed, alone and mixed
  with the numbers at the edges.

One kind of case is left out. The Rust does not promise which of a positive
and a negative zero `max` and `min` give, so two rectangles are not compared
when a zero of one sign meets a zero of the other sign at an edge.

Another kind of case is compared on this Mac alone. The sign and the payload
of a NaN that an operation makes, or that it carries through itself, are not
fixed by IEEE 754, and the Rust gives different bits for them on Arm and on
x86_64: an infinity divided by an infinity gives `0x7fc00000` on the one and
`0xffc00000` on the other. So a case whose result is a NaN that was made, as
when an infinity meets the opposite infinity in a sum or in the steps of the
square root, is compared only where the Rust and the port run on the same kind of
machine. A NaN that `clamp` hands back as it is is compared everywhere.

Even on one machine, vectorizing `Rect::inflated` can change which NaN
survives. On Apple silicon, optimized Rust multiplied `dx` by 1 before
subtracting it from `x`. This quieted `0x7fa1548a` and the subtraction
returned the other operand, `0x7fe364f8`. Scalar subtraction returned
`0x7fe1548a`. Size calculations can also swap operands. In an ARM64 Rust
probe at optimization level 1, `w + 2.0 * dx` with `w = 0x7fc00000` and
`dx = 0xffc00000` returned `0xffc00000` in the four-component calculation
and `0x7fc00000` in isolation. Reversing the inputs reversed the signs.
On x86-64, optimized Rust reversed even the isolated addition. When a
component and its offset are both NaNs, the [host test](../../crates/inuit-core/tests/inauguration-math.rs)
requires a NaN from Rust and checks the port's exact bits separately.
Origins use scalar Rust subtraction. For sizes, both emitters double the
offset first, quieting it, then add with the size as the first operand.
The expected result keeps the size's sign and payload and sets its quiet
bit (`0x00400000`). Every other component uses `Rect::inflated` directly.

No call is left out for a NaN that is not quiet. The entry of a function that
takes a number of 32 bits as a number changes it into one of 64 bits, and its
exit changes the result back, and each change makes such a NaN quiet in
Inauguration `cdfa540f`. The Rust hands the number back as it is. So, while the
test on this Mac called those functions, 83,808 calls were left out: those in
which such a number goes in or comes out. The functions that take the bits as
integers keep the number as it is, and the test calls them now. The smallest
example is under [What a newer compiler gives](#what-a-newer-compiler-gives).

The comparison found two faults in the first writing of the port. One was a
change of sign written as a subtraction from zero, which gives a positive zero
where the Rust gives a negative one; the sign bit is now turned over. The other
was a constant written in the wrong decimal. Without the library the test prints
one line and passes. The cases are in
[`rects.rs`](../../crates/inuit-core/tests/common/rects.rs), which the test of
the guest reads too.

**In the code of the guest.** The same functions are compared again as the
newer compiler writes them for `x86_64-unknown-none`, in
[`inauguration-math-guest.rs`](../../crates/inuit-abi/tests/inauguration-math-guest.rs).
It uses the harness under
[The entry of the guest moved too](#the-entry-of-the-guest-moved-too), which
reads a case of this piece in its kind 14. One case in a hundred of those drawn
from the seed is read. The harness calls twelve `-bits` functions and omits
generated NaNs as above. All 223,688 cases matched under QEMU on the Mac.
This tests the device projection arithmetic. The guest
does not enable the GPUI host's placement policy. Set `INUIT_GUEST_REQUIRED=1`
to make unavailable guest checks fail instead of skipping them.

```sh
cargo test -p inuit-core --test inauguration-math -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-math-guest -j 2 -- --nocapture
```

### The entry of the guest moved too

A guest edits a field through `inuit_edit`, which
[`inuit-abi`](../../crates/inuit-abi/src/lib.rs) gives. It takes a request and a
report as pointers and returns a code. It is written again in
[`inaug/input/edit.in`](../../inaug/input/edit.in) as `inuit-edit-entry`, in the same file
and the same library as the editing. On little-endian 64-bit targets the
public entry calls the Inauguration binding when linked. Other builds keep
the Rust implementation. The comparison tests force Rust for the reference
before calling both the public entry and the linked function. The Inauguration entry calls
`unicode-segmentation` through [two borrowed UTF-8 operations](../../crates/inuit-inaug/utf8.rs).
The core’s `move_grapheme` and public requests 4 and 5 share the same
Inauguration step. Between ASCII characters only CRLF stays together.
The Unicode library handles all other pairs. The entry checks the new text after a splice:
inserting a joiner can combine two emoji, and deleting a separator can
turn two regional indicators into one flag. A collapsed edit resolves one
boundary for both ends. Moving to an endpoint or selecting all skips the
old caret, and only an extending move needs the old anchor.

The entry gives what `inuit_edit` gives, in the same order. It refuses a null
request or report. It reads unsigned 32-bit request fields individually,
without reading tail padding, and writes the report in two little-endian
pairs. It checks that the text is UTF-8,
and for an insert the text to insert. It reports when the room lent is too
small, and only then whether the operation and `extend` are valid. It writes
the new text to the buffer of the caller byte for byte and nothing after it.
It refuses with `INVALID` a text and an inserted text whose lengths together
are above what `needed` can name, before it reads either: two spans of 2 GiB
once made the room needed wrap to zero.

Two tests compare it with the Rust:

- On this Mac,
  [`inauguration-edit-entry.rs`](../../crates/inuit-abi/tests/inauguration-edit-entry.rs)
  calls both entries on the same request and demands the same returned code,
  the same 16 bytes of the report and the same bytes in the whole buffer. It
  compares 69,036 cases with no difference: null pointers, two spans of 2 GiB
  that point far above the memory of the guest, texts that are not UTF-8, every
  operation and every `extend`, rooms around the room needed, and 20,000 drawn
  from a fixed seed. A span that long cannot be lent, so the case points the
  two spans at nothing that is mapped: an entry that read them before it
  refused their lengths would die, and both died before they were repaired.
- In the build of the guest,
  [`inauguration-edit-entry-guest.rs`](../../crates/inuit-abi/tests/inauguration-edit-entry-guest.rs)
  compares the code the compiler writes for `x86_64-unknown-none` over the
  same 69,036 cases, with no difference.

Both tests draw their cases and the answer of the Rust from one module,
[`edit_entry.rs`](../../crates/inuit-abi/tests/common/edit_entry.rs), so they
cannot drift apart.

**How the code of the guest runs on this Mac.** Install the Rust target with
`rustup target add x86_64-unknown-none`. The [comparison driver](../../crates/inuit-abi/tests/common/guest.rs)
links the Inauguration object with the same Rust core bindings and compiler
builtins as the payload. Its [linker script](../../crates/inuit-abi/tests/guest/runtime.ld)
keeps code and read-only tables together and rejects runtime state. A harness,
[`harness.c`](../../crates/inuit-abi/tests/guest/harness.c), is a program in C
built for x86_64. It copies the linked section into memory that can be
read, written and run, finds a function in the table of symbols, and calls it as
C does. This Mac runs the harness through Rosetta, so the bytes that run are the
bytes the guest runs. The same harness compares the editing itself in the code
of the guest with the Rust over 229,591 cases, in
[`inauguration-edit-guest.rs`](../../crates/inuit-abi/tests/inauguration-edit-guest.rs).
On x86-64 QEMU the relocated flat payload also passed all 69,036 cases
through its manifest entry, including positions within CRLF and after a
Unicode prepend character. The payload stayed at 1,097,728 bytes. With
individual request loads, the stack watermark including the harness was
1,424 bytes through the manifest and 1,456 bytes for a direct call.
The [Mac timings](../benchmarks/renderers.md#calling-the-field-editor-through-the-public-abi)
separate edits from movement. These checks do not exercise Space's compositor.

**The name in the manifest.** The guest knows the entry as `inuit_edit`, and
the language names it `inuit-edit-entry`. Space reads the offset of each entry
from the manifest that `scripts/inuit_payload.py` writes. The manifest prefers
`inuit_edit` when both symbols exist and uses the offset of `inuit-edit-entry`
only when the public symbol is absent. On this Mac
the binding gives Rust the name with `#[link_name]`. The compiler also accepts a
name with an underscore in `0.9.322`, although the language says that names have
none, so nothing depends on it.

### The draws that a later rectangle hides moved too, on the newer compiler

A screen is a list of records, and each is drawn over the ones before it. At
the end of `build` in [`inuit-scene`](../../crates/inuit-scene/src/lib.rs),
`compact` in [`hidden.rs`](../../crates/inuit-scene/src/hidden.rs) takes out
the records that a later solid rectangle overwrites. It is written again in
[`inaug/scene/hidden.in`](../../inaug/scene/hidden.in), bound by
[`hidden.rs`](../../crates/inuit-inaug/src/hidden.rs) and compared with the
Rust by
[`inauguration-hidden.rs`](../../crates/inuit-scene/tests/inauguration-hidden.rs).
The Rust stays where it is and Inuit still uses it.

A [`DrawRecord`](../../crates/inuit-scene/src/lib.rs) is 64 bytes: sixteen
32-bit words and no pointers. Inauguration reads fields at four-byte alignment.
It calls `memcpy` only when the destination is at least one whole record before
the source. Records already in place need no copy, even when their hidden bit
must be cleared.

`inuit-scene-hidden` takes `count` records at `records` and `runs` words of eight
bytes at `starts`. Each word is the place where a run of records begins: the
records that one node drew, which a cache keeps together. The words must be in
draw order. The function marks every record that a later solid rectangle hides,
and then takes the marked ones out. A run is kept while one of its records is
still drawn, and a hidden glyph is taken out on its own. It returns how many
records are left, which are the first ones at `records`, and it rewrites each
word of `starts` to the place where its run begins among them. When nothing is
hidden it writes nothing and returns `count`. Nothing is allocated.

**How it is checked.** The Rust's own `compact` is the measure. The cases are in
[`hidden.rs`](../../crates/inuit-scene/tests/common/hidden.rs), drawn from a
fixed seed. Half of the lists are shaped like a screen: small draws with large
solid covers among them, and rows stacked one over another. There a later record
often hides an earlier one, so that whole runs disappear and a run keeps records
that were hidden. The other lists take their numbers from a small grid and from
the edges of what a solid rectangle may have, with the two infinities and numbers
that are not numbers, and they hold records that draw no rectangle, glyph or
picture. The starts are none, one for each record, or a few of different lengths,
some of them empty.

The test compares 162,000 lists with 752,277 records. How many records are
left, every word of every record and every start are the same as the Rust gives.
In 35,700 of the lists a draw was hidden. Without the library the test prints
one line and passes.

The comparison found no fault in the port, and two in its own first test. The
Rust says that two records which hold the same number that is not a number
differ, because such a number does not equal itself. So the test compares the
sixteen words of each record, and it counts a list with a hidden draw by its
words. With the clip of a cover left out of the port, the test fails on the
first list where a draw lies inside the rectangle and outside the clip.

**In the code of the guest.** The same cases are compared as the compiler
writes them for `x86_64-unknown-none`, in
[`inauguration-hidden-guest.rs`](../../crates/inuit-abi/tests/inauguration-hidden-guest.rs).
It uses the harness under [The entry of the guest moved
too](#the-entry-of-the-guest-moved-too), which reads a case of this piece in its
kind 15: it lends the function a copy of the records and of the starts and
compares every word after the call. One case in four is read. All 40,500 cases
run with no difference. With the clip of a cover left out of the port, 2,806 of
them differ. When the compiler the test finds cannot read the type `f32`, it
prints one line and passes.

The guest harness resolves `memcpy` from the freestanding runtime. The default
renderer still uses Rust. On the Mac, copying 513 records and their run starts
and removing the first draw took 32.88 µs (32.19–34.99) with the word loop,
28.82 µs (26.18–29.79) with `memcpy`, and 2.18 µs (2.02–2.34) with Rust in the
second build. These are medians and ranges of nine alternating runs of 5,000
calls, not frame times. The fixture uses 512 translucent rectangles spaced
eight pixels apart and one opaque cover. Moving the cover past the last draw
left the no-removal ranges overlapping.

The next version reads the cover and its clip once, then reads each earlier
rectangle once. It tests the two sets of edges separately so an unordered
clip coordinate cannot hide a draw. With the same 513 records, the first
removal took 48.16 µs before and 23.25 µs after (47.40–53.97 and 22.50–23.86).
A cover past the last draw took 39.28 and 14.22 µs. Rust still took just
4.71 and 2.36 µs in the second build. These are Mac thread CPU times from
`CLOCK_THREAD_CPUTIME_ID`, ten alternating pairs of 1,000 calls after 100
warmups, including the input copies. Wall times overlapped under load. The
Mac object gained 480 bytes of code and uses no additional arena storage.
On Linux the flat guest grew by 64 bytes, from 1,839,960 to 1,840,024.
Both versions matched the same 162,000 host lists and 40,500 QEMU cases.

Both implementations now skip the search when a fill starts to the right
of every earlier origin. Inauguration also stops checking corners and edges
on the first rejection and stops looking for a visible record on the first
match. Against `6c7d7d3`, copying and compacting a row of 128 opaque 7×7
tiles spaced eight pixels apart followed by an 8×8 cover at the origin took
105.70 → 3.75 µs in Inauguration and 8.67 → 0.80 µs in Rust. The row and
cover each form one run. With the tiles also stepping down eight pixels,
Inauguration took 4.16 → 3.41 µs and the Rust ranges overlapped. These are
median Mac thread CPU times across ten alternating pairs of 500 calls after
50 warmups. The Mac object grew by 400 bytes. This measures compaction alone.

On Linux, 513 opaque tiles in increasing x order made zero calls to
`hidden-solid` instead of 512. Repeating the last origin made one call and
removed one draw. The Inauguration change matched the previous Rust on
162,000 host lists and 40,500 QEMU cases. With both implementations updated,
the dense row, rounded clip, Geist text and winding fixtures matched all
307,200 pixels before and after, with unchanged scratch and flat guest size.

Against `132c02c`, the Rust pass also tracks the smallest right and bottom
edges. Reversing the 128 tiles took 6.90 → 0.54 µs horizontally and
6.95 → 0.55 µs vertically. Forward ranges overlapped. The same experiment
in Inauguration slowed the forward row from 1.88 to 2.48 µs, so that change
stays out of the native binding.

Both passes now stop measuring after the last possible cover. On a run of
4,096 glyph records in increasing x order, copying and compaction took
32.03 → 12.98 µs in Inauguration and 10.79 → 8.91 µs in Rust. The measurements
use the same thread CPU clock, ten alternating pairs of 500 calls and 50
warmups. Each call checks the count. Each batch checks the records and run
starts against the previous Rust. Mac native code grew by 292 bytes.

On Linux, the previous Rust and the new Rust each agreed with the new
Inauguration pass on 162,000 host lists and 40,500 QEMU cases. Six fixtures
matched all 460,800 pixels, including a 52-pixel move of the trailing text.
Scratch stayed unchanged. The flat guest grew from 1,840,008 to 1,840,344
bytes with Inauguration alone and to 1,840,712 bytes with both changes.

The group check stays separate. A trial against `218d866` looked for the
first possible cover during that check. On Linux, 8,192 glyphs took 72.74 →
42.81 µs in Inauguration, but a clipped group late in the list took 36.82 →
43.28 µs (ranges 36.63–37.49 and 42.75–45.25, nine interleaved rounds on
one core). The flat guest grew by 528 bytes. On Mac, copying and compacting
4,096 glyphs fell from 6.98 to 5.39 µs in Rust. Including software paint of
the masks on a 640 × 1,024 background gave overlapping thread CPU times:
1.144 → 1.141 ms across ten alternating pairs of 30 frames. The
[shared cases](../../crates/inuit-scene/tests/common/hidden.rs) check that
a clipped group on either side of a cover leaves every draw and run intact.

```sh
cargo test -p inuit-scene --test inauguration-hidden -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-hidden-guest -j 2 -- --nocapture
```

### The reader of a decimal moved

The Rust reads a decimal with `parse::<f32>()`. Three class names of a style in
[`lower.rs`](../../crates/inuit-core/src/lower.rs) do it in five places for a
value in square brackets, as `leading-[1.5]`, `border-[3px]` and `rounded-[4px]`:
`leading`, `border_width` and `rounding`. The reader gives the number of 32
bits nearest to the value the digits name and, halfway between two, the one
whose last bit is 0. It is written again in
[`inaug/layout/decimal.in`](../../inaug/layout/decimal.in) as `inuit-decimal-read`, bound by
[`decimal.rs`](../../crates/inuit-inaug/src/decimal.rs) and compared with the
Rust by
[`inauguration-decimal.rs`](../../crates/inuit-core/tests/inauguration-decimal.rs).
It builds with the compiler installed on this Mac and a guest can run it. The
class names stay in the Rust until they move.

**Short decimals need at most one rounding step.** `decimal-quick` accepts an
optional sign, at least one digit and at most one decimal point. It leaves
exponents, special values, more than ten fractional digits and a combined
integer of 2^24 or more to the full reader. Above 2^24, `f32` skips some
integers: it can represent 16,777,218 exactly but not 16,777,217.

For `-1.25`, the reader constructs the `f32` bits of 125, divides by 100 and
sets the sign bit. Both operands are exact, even for a divisor of 10^10. Only
the division can round, with ties going to the even significand. Applying the
sign last preserves negative zero. `decimal-small` skips four bits at a time
to find the leading one. This avoids a software integer-to-float conversion
in the freestanding guest.

`inuit-decimal-read` takes a text as a pointer and a length and `room` words of
eight bytes at `work`. It gives the 32 bits of the number, or -1 when the Rust
does not read the text, or -2 less than the room it needed, which is never more
than 40 words. It allocates nothing and writes nothing outside `work`.

This is what the Rust reads, and what the port reads:

- an optional `+` or `-`;
- then `inf`, `infinity` or `nan`, in any mixture of cases, and nothing after
  it;
- or digits with one optional point and at least one digit: `123`, `1.5`, `.5`
  and `1.` are numbers, and `.` alone is not;
- then an optional exponent: `e` or `E`, an optional sign and digits.

The text must be used whole, and a space is not accepted. Digits are 0 to 9. A
NaN written with `-` keeps its sign. An exponent too large or too small is held
at its limit. A number too large gives an infinity, and one too small gives a
zero that keeps its sign.

**How the nearest number is found without a float.** The digits are read from
the first that is not 0, and every digit is kept down to the place 10^-151: at
most 190 digits, because a number with a leading digit above the place 10^39 is
an infinity and one below 10^-47 is a zero. Of the digits below, one bit says
whether any is not 0. The kept digits make a whole number, which is scaled by
2^190 and divided by a power of ten when the last digit kept lies below the
units. The quotient is then shifted until 24 bits of it remain with the bit
that says halfway and the one below it, and it is rounded to the nearest, with
what was dropped and the one bit deciding a value that lies exactly halfway.
Every halfway point between two numbers of 32 bits is an odd multiple of a
power of two that is not below 2^-150, so it is a multiple of 10^-150. So the
kept part is either at a halfway point exactly, and the one bit says on which
side the value lies, or at least 10^-151 away from it, which is more than the
part that was left out. The nearest number is found exactly.

A whole number with many digits is kept as limbs of 32 bits in the words at
`work`, the least significant first, and the first word says how many limbs
there are. The reader appends up to nine digits at a time, including trailing
zeros from a positive exponent. The new digits form the initial carry, so
one pass handles both multiplication and addition. The carry stays below
the factor, at most 10^9, so each product plus carry fits in 62 bits.
After the shift for normal numbers, all 26 rounding bits fit in one limb.

**How it is checked.** The Rust's own reader is the measure. For every text the
port must give the bits the Rust gives, and it must refuse what the Rust
refuses. The cases are in
[`decimals.rs`](../../crates/inuit-core/tests/common/decimals.rs), drawn from a
fixed seed:

- every string of one to four characters over the digits 0, 1, 5 and 9, the
  point, `e`, `E`, both signs and the letters `a`, `f`, `i` and `n`, and a list
  written by hand with the forms that must be refused;
- every number of one, two and three digits, with a point in every place and
  without one, with a sign and without one, and with one of nine exponents
  drawn for each form;
- 42,000 numbers that lie exactly halfway between two numbers of 32 bits, each
  written with its exact decimal expansion, and with four strings around it:
  one unit above it in its last place, one unit below, and a digit far beyond
  its last place above and below;
- the whole numbers from twenty below to twenty above 2^23, 2^24, 2^25, 2^126
  and 2^128, with five fractions appended;
- 24,000 numbers of 40 to 1200 digits with an exponent, numbers with a long
  run of zeros after the point, and numbers that end in a long run of zeros;
- 300,000 numbers of 32 bits as the Rust prints them, which must read back to
  the same bits.

The test compares 712,917 texts. The port gives the bits the Rust gives for
683,372 of them and refuses 29,545 as the Rust does. Lent fewer words than it
needs, the port says that it needs 40 each time, from 0 to 26 words lent, and
writes nothing beyond the words it was lent.

The comparison found three faults in the first writing of the port. After a
division the limb at the top may be 0, and the count of bits passed over no
such limb. A shift that drops bits looked for them at the top limb, where
nothing is lost, and not at the bottom. An exponent of nineteen digits grew
past what a whole number holds before it was held at its limit. A reader which
does not count a digit left out below the kept ones fails the test on its first
midpoint with a digit far beyond it. Without the library the test prints one
line and passes.

**In the code of the guest.** The same cases are compared as the compiler
writes them for `x86_64-unknown-none`, in
[`inauguration-decimal-guest.rs`](../../crates/inuit-abi/tests/inauguration-decimal-guest.rs).
It uses the harness under [The entry of the guest moved
too](#the-entry-of-the-guest-moved-too), which reads a case of this piece in its
kind 16: it lends the port the text and 40 words of work and compares the bits
the port gives. One case in ten is read. All 99,170 cases run with no
difference, with the installed compiler and with the newer one.

The first choice of one case in ten took every tenth string. A midpoint gives
its five strings one after another, so the four around each midpoint were
passed over together, and a port which does not count a digit left out below
the kept ones passed the comparison in the guest while it failed on this Mac.
The choice is now left to a second generator, so that each string has the same
chance. With that fault in the port, 441 of the 99,170 cases differ. Without
the compiler `in`, without `clang` or without an x86_64 runtime the test prints
one line and passes.

```sh
cargo test -p inuit-core --test inauguration-decimal -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-decimal-guest -j 2 -- --nocapture
```

### The class names of a style moved

Three class names of a style in
[`lower.rs`](../../crates/inuit-core/src/lower.rs) name a number: `leading`, as
`leading-5` or `leading-[1.5]`, `border`, as `border-t-2` or `border-[3px]`, and
`rounding`, as `rounded-lg` or `rounded-[4.5px]`. The functions `leading`,
`border_width`, `border` and `rounding` read them. They are written again in
[`inaug/layout/style.in`](../../inaug/layout/style.in), which imports
[`inaug/layout/decimal.in`](../../inaug/layout/decimal.in) for the number in square brackets.
They are bound by [`style.rs`](../../crates/inuit-inaug/src/style.rs) and
compared with the Rust by
[`inauguration-style.rs`](../../crates/inuit-core/tests/inauguration-style.rs).
The readers use `f32` for line heights, radii and gap scales. A unitless
gap multiplies by four, a `rem` gap by sixteen. The binding returns the
32 bits of each result in a machine word. `style-points` gives literal
widths an explicit `f32` type before that conversion. Otherwise `1.0`
produces the bits of a 64-bit float on the guest.

| Function in `inaug/layout/style.in` | Gives 1, with | Gives 0 when |
| --- | --- | --- |
| `inuit-style-leading` | `out[0]` 1 for a number of points and 2 for a multiple of the size of the font, and `out[1]` the 32 bits of the number. | The class does not begin with `leading-`, or what follows names nothing and is not a decimal the Rust reads, or the number is not finite. |
| `inuit-style-border-width` | `out[0]` the 32 bits of a width in points: nothing, `0`, `2`, `4` or `8`, or a decimal in square brackets, with `px` allowed, that is finite and not below zero. | For any other text. |
| `inuit-style-border` | `out[0]` the sides as a bit each, and `out[1]` the 32 bits of the width. | The class is neither `border` nor one that begins with `border-`, or names a width that is not read. |
| `inuit-style-rounding` | `out[0]` the corners as a bit each, and `out[1]` the 32 bits of the radius. | The class is neither `rounded` nor one that begins with `rounded-`, or names a size that is not read. |

`Lower::style` reads corner, border and line utilities in one pass per style
source. A uniform value resets only its own four sides or corners. The readers
look for a separator only after a one-byte side or a two-byte corner, leaving
dashes in decimal exponents to the number reader.

Each takes the class as a pointer and a length, two words at `out` and `room`
words at `work`, which the reader of decimals uses. It gives -2 less than the
room needed when fewer than 40 words are lent. It allocates nothing and writes
nothing outside `out` and `work`.

Two more readers live in the same file, because they stand on the reader of
decimals and on the arithmetic in software, which the file imports.

| Function in `inaug/layout/style.in` | Takes | Gives 1, with |
| --- | --- | --- |
| `inuit-style-gap-points` | the token of a class that names a gap, as `4`, `px`, `[1.5rem]` or `[2px]` | `out[0]` the 32 bits of the gap in points. A number in `rem` is sixteen times a number of points, and one without a unit is four times. |
| `inuit-style-stack-gaps` | the classes of a node as `count` pairs of words, an address and a length, and the spacing of the node and the scale of the screen as bits | `out[0]` the gap across the main axis and `out[1]` the gap along it. A class that begins with `gap-` names both, and one that begins with `gap-x-` or `gap-y-` names one. |

They do what `gap_points` and `stack_gaps` in
[`inuit-layout`](../../crates/inuit-layout/src/lib.rs) do in the Rust. The test
of the helpers of the layout compares them.

**How it is checked.** The Rust's own readers are the measure. The cases are in
[`style_names.rs`](../../crates/inuit-core/tests/common/style_names.rs): every
string of up to three characters over the letters, digits and signs that the
names use, alone and after `leading-`, `border-` and `rounded-`; every side and
corner with every size of the two scales and the forms near them; 400,000
classes with a decimal in square brackets or plain, about one in ten of them
far out, near the smallest and the largest numbers of 32 bits; and longer names
drawn from a fixed seed. Every class is asked of all four readers. The test
compares 2,784,984 calls, of which 301,906 read the class, and finds no
difference in whether a class is read or in a word written. A port that takes a
number of exactly two for points fails on `leading-[2]`, which the Rust reads
as a multiple. The comparison passes with the installed compiler and with the
newer one. Without the library the test prints one line and passes.

The comparison found one fault in the port and reading found another. A
multiple of the font was marked as a number of points at first. The other was
in the multiplication by four: a number below the smallest one with a leading
one can grow past it by more than one step, and the port wrote the wrong power.
No case had reached it, because the decimals in the cases never went below
10^-10; the far-out decimals were added for it.

With the installed compiler the port crashed on its second call, on a width of
one digit. Only the binding of the class names named its own functions, so the
linker removed the functions of the reader of decimals that they call, and a
branch to a fixed distance ended in other code. The binding now names every
function of the reader too, as [How it is built and
checked](#how-it-is-built-and-checked) says.

**In the code of the guest.** The same cases are given to
[`inauguration-style-guest.rs`](../../crates/inuit-abi/tests/inauguration-style-guest.rs)
in `inuit-abi`, which compares them as the compiler writes them for
`x86_64-unknown-none`. `inaug/layout/style.in` and `inaug/layout/decimal.in` are compiled into
one object, with the installed compiler and with the newer one. The harness
reads a case of this piece in its kind 17: it lends a reader the class, two
words and 40 words of work, and compares whether the class is read and every
word written. One case in ten is read: 281,840 cases.

All 281,840 cases run in the code of the guest with no difference, under QEMU
as [The entry of the guest moved too](#the-entry-of-the-guest-moved-too) says.
Without the compiler `in`, without `clang` or without a way to run code of
x86_64 the test prints one line and passes.

```sh
cargo test -p inuit-core --test inauguration-style -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-style-guest -j 2 -- --nocapture
```

`inuit-style-line-limit` reads a class without decimal work space. It returns
zero for `truncate`, a positive signed 32-bit count for `line-clamp-N`, and
−1 otherwise. `line_limit_of` uses the Rust parser without the library.
The two utilities stay distinct so `textOverflow` can cancel truncation
without losing an earlier clamp.

`inuit-style-origin` reads the nine transform pivots as fractions of the
group's width and height. `inuit-style-blur` reads the named blur scale.
The Rust binding parses bracketed pixel values as finite nonnegative `f32`s. The caller
applies screen scale once, after reading the class. Both readers use the
same borrowed class bytes on the host and in the freestanding guest.

**Inuit reads a class through Inauguration** when the build has linked their
library. `inuit-core` reads a leading, a border and a radius through
`leading_through`, `border_through` and `rounding_through` in `lower.rs`, and
`inuit-layout` reads the gaps of a stack through `stack_gaps_through`. The Rust
functions stay as they are, as the measure and as the way when nothing is
linked. The line-limit and group readers check the length before reading in
little-endian words. The other readers use `load8`. None reads beyond the
class. Layout lends only `gap-` classes in declaration order. It uses the
node's spacing directly if there are none. Each side of the binding reserves
four entries for short lists and 48 only for longer lists. Rust reads nodes
with more than 48 classes or numbers needing over eight words. The
comparison of the layout reads every stack through that binding too, beside
the reader that is lent the words directly.

### The arithmetic of numbers of 32 bits moved, in software

The layout of a screen adds, multiplies, divides and compares lengths in
numbers of 32 bits, and a guest without vector registers has no instruction
for them. So the sum, the difference, the product, the quotient, the square
root, the larger and
the smaller of two numbers are written again in
[`inaug/layout/soft.in`](../../inaug/layout/soft.in), on the bits of the numbers and with
whole numbers alone, bound by
[`soft.rs`](../../crates/inuit-inaug/src/soft.rs) and compared with the Rust by
[`inauguration-soft.rs`](../../crates/inuit-core/tests/inauguration-soft.rs).
The file builds with the compiler installed on this Mac and a guest can run it.
Inuit still computes with the instructions of the machine.

| Function in `inaug/layout/soft.in` | Takes the bits of | Gives the bits of |
| --- | --- | --- |
| `inuit-soft-add` | two numbers | Their sum, as `+` gives it in the Rust. |
| `inuit-soft-take` | two numbers | The first less the second, as `-` gives it. |
| `inuit-soft-times` | two numbers | Their product, as `*` gives it. |
| `inuit-soft-over` | two numbers | The first by the second, as `/` gives it. |
| `inuit-soft-root` | one number | Its square root, as `sqrt` gives it. |
| `inuit-soft-larger` | two numbers | The larger, as `max` gives it: the other one when one is not a number. |
| `inuit-soft-smaller` | two numbers | The smaller, as `min` gives it. |

Each rounds to the nearest value and, halfway between two, to the one whose last
bit is 0, as IEEE 754 says. A sum keeps three bits more than it needs and one bit
for what lies below them, which is enough to round it once. A product of two
numbers of 24 digits takes 48 digits at most, which a whole number of 64 bits
holds, so it is rounded once from all its digits. To find the leading bit,
`soft-width` skips groups of 32, 16, 8 and 4 bits before counting the last
four bits one at a time. Only the copy used to count bits changes.
For a quotient the digits of
both numbers are moved up to a leading one, the first is multiplied by 2^24,
and by two when it is the smaller, and divided by the second: the quotient has
25 digits, the last is exactly the half of what is kept, and what remains says
whether the value lies above the half. For a square root the digits of the
number are moved up to a leading one, and once more when the power of their unit
is odd, so that the unit has a root among the powers of two. The root of the
digits is found to 38 digits at least, by the root of the digits multiplied by
2^26, and rounded to 24 from the digits below and from what remains of the
square. A number that is not a number
comes back with its bit that marks it quiet set, and the one that is not quiet
wins when both operands are such numbers. Nothing is allocated and nothing is
written.

**How it is checked.** The Rust's own operators on numbers of 32 bits are the
measure. The cases are in
[`soft32.rs`](../../crates/inuit-core/tests/common/soft32.rs): every pair of
twenty-eight numbers at the edges, every pair of a smaller set around the
smallest and the largest numbers with a leading one and the two infinities, and
five million pairs from a fixed seed: patterns of bits, a number with one a few
steps away of either sign, and numbers whose powers of two lie within thirty of
each other, where a difference leaves little, a product lands on the
smallest numbers and a quotient falls below the smallest number with a leading
one. The test compares 5,015,184 pairs and 40,121,472 calls. For mixed signed
zeros, the software contract selects +0 for `max` and −0 for `min`.
Rust [does not guarantee the bits of an arithmetic NaN](https://doc.rust-lang.org/std/primitive.f32.html#nan-bit-patterns).
For example, zero divided by zero gives `0xffc00000` on Linux x86_64 and
`0x7fc00000` in the software implementation. The host tests compare computed
NaNs by class in arithmetic, layout, picture placement and distance. Other
results, including integer fields, copied words and pixel coverage, still
require exact bits. Without the library the test prints one line and passes.

The comparison found four faults in the first writing of the port: the sum was
counted in the wrong unit, so that one and one gave a very small number; a
result just above the smallest number with a leading one came out on the grid
of the numbers below it; a very wide shift took a value at the half for one
below it; and a NaN that is not quiet did not win over one that is. The helpers
of the layout found a fifth, in the comparison of one number with another: a
zero with a plus was taken for above a zero with a minus, where the Rust says
that neither zero is above the other. The quotient added a sixth: in the
smallest range the whole quotient was compared with the half, and not only the
digits below those kept.

**In the code of the guest.** The same cases are given to
[`inauguration-soft-guest.rs`](../../crates/inuit-abi/tests/inauguration-soft-guest.rs)
in `inuit-abi`, which compares them as the compiler writes them for
`x86_64-unknown-none`. The harness reads a case of this piece in its kind 18:
an operation, two numbers and the bits the Rust gives. A result that is a NaN
is left out there, because the two kinds of machine give it different bits, and
so is the larger or the smaller of two zeros of different signs. One pair in
fifty of those drawn from the seed is read: 727,307 cases.

All 727,307 cases run in the code of the guest with no difference, under QEMU.

```sh
cargo test -p inuit-core --test inauguration-soft -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-soft-guest -j 2 -- --nocapture
```

**With the self-hosted compiler.** On Apple silicon, pass the stage 3 executable
from Inauguration's `scripts/check-native-bootstrap.sh --out` to
[`check-bootstrap-soft.sh`](../../scripts/check-bootstrap-soft.sh):

```sh
sh scripts/check-bootstrap-soft.sh /path/to/compiler
```

The script adds a module name to the unchanged `soft.in`, assembles the
compiler's output and links that archive alone into `inuit-inaug`. It runs
the same host comparison and fails if the binding is absent or the comparison
skips any calls. The guest check above uses the separate x86_64 backend.

### The small helpers of the layout moved

Nine functions of [`inuit-layout`](../../crates/inuit-layout/src/lib.rs) work
on numbers alone: `fixed`, `sized`, `along`, `across`, `width_of`, `height_of`,
`limit_of`, `gaps` and `clipped`. They are written again in
[`inaug/layout/layout.in`](../../inaug/layout/layout.in), bound by
[`layout.rs`](../../crates/inuit-inaug/src/layout.rs) and compared with the
Rust by
[`inauguration-layout.rs`](../../crates/inuit-layout/tests/inauguration-layout.rs).
`clipped` intersects the parent and child bounds in `f32`. If the boxes
only touch or miss entirely, it returns an empty clip at the parent's
origin. With no parent clip it copies the child rectangle unchanged.
`sized` takes the smaller `f32` directly. When both lengths are zero it
keeps the negative sign if either length has it. For two NaNs the binding
quiets the content NaN and preserves its sign and payload, since Rust leaves
the choice unspecified. `limit_of` keeps a positive
length and returns positive zero for a negative length, either zero or NaN.
`gaps` rounds the child count to `f32` before subtracting one, as Rust does.

For each child, `inuit-layout-cross` decides how much room the stack offers
across its main axis. The plan reuses that constraint during shrinking,
measurement and placement. Walking the children first without growth and
then with growth removes the separate order array. The plan still costs
24 bytes per child including the measured size. A single child stays on
the stack.

An overlay uses `inuit-layout-cross` on both axes. Its inner dimensions are
limits without stretch. Fill consumes the room left after margins, automatic
and fit children can take less, and explicit sizes can overflow the clip.

Grid cells use the same constraint with stretch enabled. The resolved track
size is both the fixed room for automatic children and the limit for fit
children. Row measurement uses the same width as placement.

The grid also calls `inuit-layout-grid-lines` for each axis. Rust reads the
classes and translates relative line numbers. Inauguration resolves the first
line and span before placement. With no fixed line,
the larger span wins and the start stays automatic. The [host test](../../crates/inuit-layout/tests/layout.rs)
checks the resulting rectangles. The [guest harness](../../crates/inuit-abi/tests/guest/harness.c)
checks seven intervals, including reversed and negative lines, and guards
both sides of the two output words.

When all cells are automatic, one row tall and the same span, a single
`inuit-layout-grid-flow` call computes the row capacity and grid bounds.
Rust fills the rows in order. Mixed spans, reserved cells and builds without
the helper use the general occupancy pass.

`inuit-layout-grid-place` borrows the existing area table, finds the implicit
edges and places items on definite rows before advancing the automatic cursor.
Each record holds two words: the column and row, each a signed 32-bit start
and a 32-bit span. `inuit-layout-grid-rows` first checks that all definite row
ranges share a row and that cells needing a column have at most two distinct
widths greater than one. On a match it merges blocked starts in 64-column
windows and keeps a cursor for each wider span. Single-column cells consume
openings in order. A wider placement in that window invalidates it.

Otherwise `grid-band` uses the 72 work words as a rolling occupancy map.
The band covers all definite rows and the tallest automatic item. Each row
needs one word per 64 columns. The cursor clears a row only when it moves
past it. If the map runs out of room, `grid-fill-rows` treats completed
placements as reservations and searches the remaining rows directly.
Repeated measurements of the same node reuse the completed area table
within one layout call. Track sizes still depend on the available space.

For grids of at least 64 cells with reservations, `inuit-layout-grid-sparse`
can place the remaining automatic cells without scanning every child per
opening. Reservations must be ordered by starting row in either direction,
the grid must fit in 128 columns and each remaining cell must be one row tall
with an automatic column. Two words hold the blocked columns until a reservation
starts or ends. Only a failed search from the left edge can skip all rows up
to that change.

For mixed heights, `inuit-layout-grid-expiry` tracks the last occupied row
end in each of up to 128 columns. The cursor never moves up. A reservation
that starts below the first row can leave a gap, so the helper checks up to
eight such reservations separately against each cell's full height. The
binding lends 576 stack bytes. For a fixed column on an automatic row, the
cursor moves down to the latest expiry across its span, then skips any
overlapping reservations. It stays at the cell's starting column. When every
cell has an automatic row and one fixed column, the same preflight selects
a loop that reads and updates only that column's expiry. For more
reservations or grids outside these limits, `grid-cursor` scans fixed runs at
either end separately so a tall reservation cannot keep expired middle rows
in the scan. The Rust reference runs only without the binding or when a test
selects it. Neither path allocates another area table.

When auto tracks have several multi-track span lengths, `inuit-layout-grid-order`
orders the borrowed child indices by span length and then source position.
It keeps ascending indices, reverses descending ones and uses an in-place
heap otherwise. The area table stays in source order for placement and paint.

For a child on one track with a finite gap, `inuit-layout-grid-single`
returns the new size directly. A pixel track stays fixed, a fraction keeps
the larger size and an automatic track adds the rounded shortfall. That last
addition can round differently from taking the larger size.

For other spans, `inuit-layout-grid-contribution` subtracts the gaps and
the space already occupied in its span. Fractional tracks claim the remainder
as a group. Rust splits it by weight in `f64` to keep large weights in range.
Without fractions, Inauguration returns the increase per automatic track.

Rust measures the tracks and writes their sizes and offsets in two scans.
Between them `inuit-layout-grid-space` keeps a fixed extent or caps the
natural length at the available space before applying the inner minimum.
It reserves pixels and gaps and divides the rest between automatic and
fractional tracks. Only the totals and constraints
cross that binding, once per axis. The host checks the three results against
Rust and the guest repeats the [same cases](../../crates/inuit-layout/tests/common/grid_space.rs).

For sparse equal axes of at least 1,024 tracks, `inuit-layout-grid-checkpoints`
writes one size and offset per 64 tracks. Within one exponent, the spacing of
positive `f32` values is constant. The first addition settles halfway ties on
an even value. The second gives the exact increment in units of that spacing.
The helper advances by that increment only up to the last value with the same
exponent, then adds again. Equal runs of at least 1,024 implicit or numeric
tracks use the same arithmetic from their current offset without writing
checkpoints. Short runs and zero strides keep the direct loop in Rust.

| Function in `inaug/layout/layout.in` | Takes | Gives |
| --- | --- | --- |
| `inuit-layout-fixed` | a size as a kind and the bits of a number | 1 with the bits of the number for a number of points, and 0 for any other size. |
| `inuit-layout-sized` | the size a node names, a size the caller fixed, a limit and the size of the content | The size of the node along one axis. |
| `inuit-layout-cross` | child size, stretch alignment, fixed room, limit and margins | The height constraint in a row or width constraint in a column. Fill takes fixed room or the limit. Stretch only fixes an automatic size when the stack has a fixed size. Explicit points ignore margins. |
| `inuit-layout-align` | measured width and height, axis, available space, both margins and alignment | Cross-axis offset in a stack. A wrapped row centres or end-aligns the entire margin box within its own line, then adds the top margin. Start and stretch keep the near margin. |
| `inuit-layout-along`, `inuit-layout-across` | two sizes and an axis | The first in a row and the second in a column, and the other way about. |
| `inuit-layout-width-of`, `inuit-layout-height-of` | an axis and two constraints | The constraint on the width, and on the height. |
| `inuit-layout-limit-of` | a constraint | The limit, and not below zero; or nothing when the size is left to the content. |
| `inuit-layout-gaps` | how many children | How many gaps lie between them. |
| `inuit-layout-extent` | measured length, gap and count of children or wrapped lines | Total length after adding the gaps. The count converts to `f32` before subtracting one. NaN results use `0x7fc00000` on both targets. |
| `inuit-layout-cross-extent` | child width and height, axis, cross margins and running maximum | Largest child height in a row or width in a column, including margins. Start at positive zero and keep the previous maximum on ties or a NaN child extent. |
| `inuit-layout-main-extent` | child width and height, axis, main margins and used length | Add the margins to the child width in a row or height in a column before adding to the running length. Gaps come later. NaN results use `0x7fc00000`. |
| `inuit-layout-advance` | child width and height, axis, leading and trailing margins, gap and cursor | Add each margin separately to the main size, then the gap. Add that step to the cursor last. NaN results use `0x7fc00000`. |
| `inuit-layout-outer` | fit flag, fixed length or `2^32` for absent, padded length | Keep the padded length for fit or an absent fixed length. Otherwise keep the fixed length. Copy the selected bits unchanged, including signed zero and NaN payloads. |
| `inuit-layout-balance` | room, measured length, gap and child count | Signed space for growth or shrinkage after gaps. A lone child that fits and cannot grow needs no distribution. |
| `inuit-layout-scroll` | content length, inner viewport length and requested offset | Applied offset and maximum travel, in device pixels. |
| `inuit-layout-inset` | four writable padding words and four border widths, top, right, bottom, left | Replaces the padding words with the content insets in the same order. |
| `inuit-layout-box` | width and height, minimum pair and maximum pair | Final width and height in two borrowed words. |
| `inuit-layout-stack-bounds` | optional fixed size and limit, minimum, maximum and inset for one axis | 0 for unconstrained, 1 for limited or 2 for fixed. The last two write the outer bound and inner room. |
| `inuit-layout-wrap-room` | optional outer limit, minimum width, maximum width and horizontal inset | Nonnegative line width. `2^32` means no limit on input or no wrap width on output. |
| `inuit-layout-overflows` | content and available length | Whether content exceeds room plus half a device pixel. |
| `inuit-layout-inner-room` | resolved outer length and total inset | Space for stack contents or wrapped-line justification after subtracting the inset. Nonpositive and NaN results give positive zero. |
| `inuit-layout-child-room` | room, used length, gap, child count, margins, wrap, shrink and fill | First measurement of an unfixed child. Wrapping reserves margins on a fresh line. Shrinking siblings that do not fill see the whole row. Other children get the remaining room after gaps. |
| [`inuit-layout-wrap`](../../inaug/layout/stack.in) | up to 16 outer sizes in writable triples, count, first child index, room, gap and five state words | Returns the number of lines closed. Each output triple replaces a consumed input with the exclusive end index, height and width without gaps. The state carries the open line's width with gaps, height and width without gaps, then the widest closed line and sum of closed heights. |
| `inuit-layout-justify` | room, occupied length before gaps, minimum gap, child count and justification | First child offset and gap for a stack or one wrapped line. Space-between keeps the minimum gap on overflow and leaves a lone child at the start. Mode 4 halves the signed free space. A centred, non-scrolling row without explicit wrapping opts in with `style.classes: ["inuit-center-overflow"]`. It measures auto text at its natural width. Ordinary centring still starts at the leading edge on overflow. |
| `inuit-layout-text-origin` | spare width and height, alignment, paragraph direction and multiline flag | Horizontal and vertical offsets before scrolling. Logical start and end reverse for right-to-left paragraphs. Centred multiline fields still start on the first row. |
| `inuit-layout-caret-shift` | aligned pen position, inner width, left and right padding and bar width in device pixels | Signed scroll to keep a single-line caret visible, including when negative tracking moves it left of the field. |
| `inuit-layout-row-shift` | caret, anchor and both marked row tops, line height and inner height | Scroll to show the lowest row without hiding the active end of a backward selection. |
| `inuit-layout-missing-accent` | borrowed UTF-8 cursor, font lookup and multiline flag | Rust supplies the next scalar or ASCII run tail and the font's coverage. Inauguration checks the base and joiners to decide whether a missing mark needs a span. Layout reuses the answer across widths for one pass. Neither handle survives the call. |
| `inuit-layout-joined-accent` | two Latin runs, a nonempty run of combining marks and a font lookup | Rust splits the word at the joiner and reads each letter run. Inauguration rejects ligatures within and across runs before checking the font for each mark. A final mark needs no following letter. Kerning and row placement share the rule. |
| `inuit-layout-grid-lines` | two signed lines (`i32::MIN` for automatic) and their spans | First line and number of tracks. |
| `inuit-layout-grid-flow` | cell count, common span, explicit column and row counts | Cells per row and final column and row counts, or zero without writing on overflow. |
| `inuit-layout-grid-place` | mutable area table, count, explicit columns and rows, 72 work words, four output words | Writes automatic starts and returns 1 with left, width, top and height, or 0 on failure. Failure can follow partial writes. |
| `inuit-layout-grid-rows` | mutable area table, cell count, leftmost column | Writes only automatic column starts on definite rows. Returns 1 on success, 2 for general search without writing, or 0 for invalid spans, a reserved left edge or overflow. Only placement overflow can follow partial writes. |
| `inuit-layout-grid-sparse` | mutable area table, count, left, top, right, explicit rows | Writes automatic starts and returns the bottom line, −2 for fallback without writes or −1 for invalid bounds or overflow. |
| `inuit-layout-grid-expiry` | same arguments plus 72 writable 64-bit words | Same result codes. A decline leaves the area table unchanged. |
| `inuit-layout-grid-order` | area table, mutable child indices, index count, row flag | Sorts indices by span and source position without moving areas. |
| `inuit-layout-grid-single` | current size, track weight and child size | Updated size of one track. |
| `inuit-layout-grid-checkpoints` | output pairs, pair count, track count, size and gap | Offset after the last step, including the trailing gap. Returns `2^32` without writes for an invalid loan or an unsupported step. |
| `inuit-layout-grid-advance` | starting offset, stride and track count | Offset after sequentially rounded additions. Returns `2^32` unless offset and stride have clear sign bits and are finite and count is in 1..2³¹−1. |
| `inuit-layout-grid-contribution` | child size, gap count and length, occupied length, fraction flag and auto count | Total length for fractions or increase per auto track. |
| `inuit-layout-grid-space` | rigid and automatic lengths, fraction weight and unit, auto count, fixed size, limit, inner minimum and wrap | Spare length, optional shrink ratio and extra per auto track. Absent lengths use `2^32`. |
| `inuit-layout-clipped` | a clip, which may be absent, and the rectangle of a node | The part of the clip inside the rectangle, or an empty one at the corner of the clip. |

A size comes as 0 for one the content decides, 1 for a number of points, 2 for
all the room and 3 for the size of the content. A constraint comes as 0 for a
size the caller fixed, 1 for the most the caller lets a node take and 2 for the
size of the content. An axis comes as 0 for a column and 1 for a row.

**How it is checked.** The Rust's own functions are the measure. The cases are
in [`layout.rs`](../../crates/inuit-layout/tests/common/layout.rs): the
twenty-eight numbers at the edges two, three and four at a time; rectangles on
a small set of corners and sizes, with a clip and without; every count of
children up to three thousand; counts around the halfway point between
successive `f32` values at powers of two from 2²⁴ to 2⁶²; patterns of bits
from a fixed seed; and every
short string over the alphabet of the class names as the token of a gap.
When content and its limit are zeros of opposite signs, `sized` keeps the
negative zero on both paths. Rust's `f32::min` alone can choose either sign.
The shared cases exercise both signs as limits and compare the result bits.
The tests still exclude ambiguous signed-zero ties at clip edges. Without
the library the host test prints one line and passes. With the library
required, the host compares 6,666,959 layout helper calls with Rust.

The comparison found two faults in the first writing of the port: the count of
gaps came back as a whole number and not as the bits of a number, and the
arithmetic compared two zeros wrongly, as told under the arithmetic in
software. A port that does not take one from the count of children differs on
2,999 of the cases the guest reads.

**In the code of the guest.** [`inauguration-layout-guest.rs`](../../crates/inuit-abi/tests/inauguration-layout-guest.rs)
in `inuit-abi` compares the same cases as the compiler writes them for
`x86_64-unknown-none`. Kind 19 includes individual gap tokens and stacks
of classes borrowed from the case buffer. The harness checks both axes
and the boundaries of the output and scratch buffers. It runs the fixed
cases, including both signed-zero limits, and one in fifty seeded cases.
The 630,216 cases include 112 outer lengths, 82 cursor advances, 82 main extents, 80 cross extents, 84 stack extents,
63 inner lengths and 60 wrapping widths with both signs of zero, infinities and NaNs,
1,053 stack bounds and 14 sets of insets covering unequal edges, rounding,
signed zero and overflow, 245 box sizes with unequal, crossed, negative or
nonfinite limits, 21 overflow checks, six NaN bounds, 84,144 stack gaps, 825 single-line caret positions,
1,152 multiline shifts, 240 text origins, 1,082 signed balances, 48 scroll bounds, 5,400 justification cases,
1,152 cross-axis constraints with independent fixed sizes and limits and
480 offsets for rows and columns with unequal margins and overflowing children.
The harness guards both ends of the offset and gap pair. The origin reference mirrors
the column index for right-to-left text and checks both offsets as `f32`
bits, including fractional and negative spare room. The row reference computes the overflow of each
endpoint separately, including fractional lines and zero-height fields. The
caret reference clamps the pen between the two outer edges and measures
the difference, independently of the insets used by Inauguration.
Swapping the two axes in a control run caused 15,237 mismatches.

```sh
cargo test -p inuit-layout --test inauguration-layout -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-layout-guest -j 2 -- --nocapture
```

**What the two that read a number cost.** The comparison of the second wave of
speed-ups timed each helper alone, through Inauguration as the layout calls it
and through the Rust. The gaps between the children of a node with 320 children
cost 96 ns through Inauguration and 0.3 ns through the Rust, and the classes of
a stack with two classes 513 ns and 4 ns. Both read a number: the first makes a
count a number of 32 bits and the second reads a class such as `gap-3`. So
`gaps` takes from the count in a number of 32 bits, the reader of decimals
reads a decimal with few digits with one division, and the products of the class
names are made in numbers of 32 bits. In the library of this Mac the gaps
between 320 children now cost 28 ns, where they cost from 64 to 78 ns, and the
classes of a stack with two classes 71 ns, where they cost from 340 to 460 ns.
Through the binding, as the layout calls them, they cost 30 ns and 98 ns in a
release build on this Mac. In the code of the guest, under Rosetta, they cost
264 ns and 608 ns, where they cost 277 ns and 1,047 ns.

**Inuit lays a screen out through Inauguration** when the build has linked
their library. The nine helpers are called through `fixed_through`,
`sized_through`, `along_through`, `across_through`, `width_through`,
`height_through`, `limit_through`, `gaps_through` and `clipped_through` in
`inuit-layout/src/lib.rs`. That crate forbids unsafe code, so each call is a
safe method of the binding, which lends the function the words it writes. The
Rust functions stay as they are, as the measure and as the way when nothing is
linked.

### Embedded pictures

The host reads the address and lends [`inuit-base64`](../../inaug/image/base64.in)
one output byte per eight available bits, rounded down, plus a 256-byte
lookup table initialized to 255. Inauguration fills the alphabet, decodes
whole groups and collects individual digits across line breaks and padding.
It ignores all non-alphabet bytes and discards incomplete final bits, as
the Rust fallback does. The guest comparison inserts every byte at four
input lengths and checks both targets against an independent bit stream.
This tests the decoder in isolation. The guest still receives picture pixels
from its caller and does not open files or data addresses.

The freestanding renderer also omits the PNG and SVG libraries. A program
that reads picture files through `inuit-image` enables `image-decode` on
`inuit-inaug`, so it keeps both native decoders even on `x86_64-unknown-none`.
Hosted builds keep them unconditionally. The [payload manifest](../../scripts/inuit-payload.sh)
lists the native files actually linked into Space's renderer.

### PNG allocation budget

[`inuit-png-size`](../../inaug/image/png.in) uses the decoder's four-byte
pass descriptions to count filtered bytes before allocation. It skips empty
passes, rounds each packed row separately and charges one filter byte per
row. The 128 MiB budget includes straight RGBA output and a spare byte for
the end of the compressed stream. The seven Adam7 records occupy 28 bytes
instead of 224 on 64-bit targets. This saves static table space, not pixel
memory. The [boundary test](../../crates/inuit-image/src/png.rs#L693) fits
32,832 × 511 RGBA8 exactly in ordinary order and rejects the extra filter
bytes in interlaced order without allocating the image.

### Reuse the inflated RGBA8 image

For non-interlaced RGBA8, [`inuit-png-compact`](../../inaug/image/png.in)
restores all five filters in the inflater's buffer. It checks every row
before writing. Even an [unknown filter on the last row](../../crates/inuit-image/src/png.rs#L737)
leaves the whole input intact for Rust to report the error. The 128 MiB
limit still applies before inflation. The [decoder](../../crates/inuit-image/src/png.rs#L140)
shortens the vector without shrinking its capacity. It keeps one byte per
row and the inflater's spare byte beyond the pixels.

Each row reads its deltas before the output can overwrite them. None copies
the bytes. Up reads the preceding output row. Sub starts each row at zero
and adds the four channel deltas in separate 16-bit lanes. Average rounds
the mean of the left and upper bytes down. Missing bytes count as zero.
On the first row, Paeth reduces to Sub. On later rows it predicts each byte
from the left, upper and upper-left bytes,
[in that order on ties](../../crates/inuit-image/src/png.rs#L394).
The first column predicts the pixel above. If the left or upper pixel
equals the upper-left pixel, the other wins without a per-channel comparison.
When the left and upper-left pixels match and all four deltas are zero,
[`png-paeth`](../../inaug/image/png.in#L190) copies the pixel above without
unpacking it. That keeps the next left and upper-left pixels equal.
After a run of copies, the [next nonzero delta](../../crates/inuit-image/src/png.rs#L808)
uses the upper pixel in its own column. Full comparisons use four lanes
in one word, with the channel bytes at bits 8, 24, 36 and 52.

Outside this path, [`inuit-png-average`](../../inaug/image/png.in#L61)
restores RGBA16 Average rows with a predecessor in the same pass, including
Adam7. [Rust](../../crates/inuit-image/src/png.rs#L313) handles Average
when the pass has no preceding row. All remaining Average and Paeth cases
also stay in Rust. In separate row tests, the native predictors took longer
than Rust for RGB8 and grey-alpha 8.

In an earlier Apple Silicon comparison, reusing Sub for a 4,096 × 1 Paeth
strip reduced allocation requests from 32,770 to 16,386 bytes. Twelve
samples of 30 decodes gave overlapping CPU ranges (32–44 versus 30–37 µs).
The 780 × 1,688 companion PNG requested 5,268,249 bytes instead of
10,534,809 for the two buffers. The returned vector retains 1,689 extra
bytes of capacity (one per row and one spare). With eight adjacent pixels
copied per loop, Mac median decode CPU time fell from 4.25 to 3.72 ms
across ten alternating pairs after two warmups, 120 decodes per sample.
This compares the combined change with `76daea5b`. Reusing storage alone
did not reliably speed up decoding.

### PNG Average and Paeth costs

The table measures the original in-place Average and Paeth filters.
Against `08735427` with `INUIT_INAUGURATION=required` on both sides,
the 513 × 256 RGBA8 mixed ramp went from two allocations to one. Peak live
heap fell from 1,050,881 to 525,569 bytes on Linux and in the guest. A
491 × 311 image with a filter chosen per row fell from 1,221,920 to
611,116 bytes. These counts exclude the input and allocator overhead.
None, Sub and Up already shared one buffer. Adam7 still needs two.

| Synthetic RGBA8, 513 × 256 | Linux x86-64 CPU change | Guest ticks before | Guest ticks after |
| --- | ---: | ---: | ---: |
| Ramp, cycle through filters 0 to 4 | −6.84% | 21,791,806 | 23,280,411 |
| Ramp, Paeth only | −3.85% | 36,554,427 | 40,932,764 |
| Noise, Average only | +2.10% | 32,267,769 | 34,471,517 |

Each Linux sample decoded from memory, checked every byte and freed the
image after four warmups. The table gives the median paired change over
24 blocks, summing CPU time across four link addresses 16 bytes apart.
The noisy Average result varied: the middle 12 changes spanned −1.67% to
+3.37%. At the default address the main run took 3.19% longer.
QEMU 10.0.13 ran the checked `x86_64-unknown-none` decode twice with
`-icount shift=0,sleep=off` and allocation counters. Both runs gave the same
virtual ticks. Paeth cost 11.98% more ticks on the ramp, where 130,560
pixels needed the full predictor. Ticks count emulated work, not host time.

Against `c7bda1a1`, the revised helper saves 43 x86-64 instructions per
full prediction and 45 per Paeth row after the first, including its first
pixel. With `in` at `f65ca486`, the same checked ramp decode fell from
40,932,771 to 35,307,216 guest ticks with one 525,569-byte allocation.
The cycling ramp fell from 23,280,418 to 22,155,307 ticks. Noise with
Average alone stayed at 34,471,524 ticks.

To recreate the ramp, start at `(x, y) = (0, 0)` and take the low byte of
each Python expression `(3*x + 5*y, x + 2*y, (13*x) ^ (7*y), 255 - x//13 - y//17)`.
For noise, start `s = 0x13572468`. Before each pixel in row order, set
`s = (1664525*s + 1013904223) & 0xffffffff` and emit its four bytes least
significant first. Subtract the row's predictions modulo 256, prefix the
filter byte and compress the rows together with zlib 1.3.1 at level 6.

Put `in` from Inauguration `f65ca486` on `PATH` and install the Rust target
`x86_64-unknown-none`. From the repository root, run the host tests and
build the guest library with and without the native bindings. These checks
do not time the decoder or boot QEMU.

```sh
set -e
for mode in required off; do
    INUIT_INAUGURATION=$mode cargo test --locked --release -j 4 -p inuit-image
    INUIT_INAUGURATION=$mode cargo build --locked --release -j 4 \
        -p inuit-image --lib --target x86_64-unknown-none
done
```

### PNG Up and Sub rows

[`inuit-png-add`](../../inaug/image/png.in) restores each Up byte by adding
the byte directly above it in the same pass, modulo 256. It adds the low seven
bits of eight lanes together, then restores each high bit with XOR. No carry
reaches a neighbour. The first row has no predecessor. The [decoder tests](../../crates/inuit-image/src/png.rs)
exercise unaligned rows, trailing bytes and strides from one through eight.

Median µs per decode, including allocation, inflate and pixel comparison:

| Image | Linux x86-64 Rust → native `.in` | macOS arm64 Rust → native `.in` |
| --- | ---: | ---: |
| 513 × 256 RGBA, all Up | 2,631 → 2,160 | 573 → 463 |
| `adam7.png` | 229.6 → 215.3 | 72.3 → 70.6 |
| `sixteen.png` | 353.7 → 320.5 | 120.7 → 118.0 |

One release executable alternated the [earlier decoder](../../crates/inuit-image/src/png.rs)
and the new decoder. After two warmups, each of ten pairs decoded the Up
fixture 40 times and each mixed image 200 times from memory. Every output
matched libpng. The all-Up ranges were 2,606–2,909 versus 2,135–2,374 µs on
Linux and 572–576 versus 459–468 µs on Mac. The mixed images do not isolate
the filter. A separate port of all filters slowed Adam7 on both hosts.

For 16-bit RGBA Sub rows the same loop reads one reconstructed pixel behind
the current one. The first eight bytes stay unchanged. On arm64 macOS the
median CPU time for a 513 × 256 all-Sub image fell from 2,152 to 1,833 µs
against the previous reader.
Each of 12 alternating pairs decoded and checked 30 images per version after
two warmup pairs. The Up and mixed-image ranges overlapped. Restoring
four-byte Sub before copying the row was slower in a separate trial.
Combining restoration and compaction reduced buffer requests on a 513 × 256
RGBA8 Sub image from 1,050,881 to 525,569 bytes. Against `0f938295`, median
Mac CPU time fell from 776 to 748 µs across 14 alternating pairs of 30
decodes after two warmups. Mixed None, Sub and Up rows saved the same space
without a clear speed gain.

### PNG transparency keys

On 64-bit targets [Inauguration](../../inaug/image/png.in) expands grey
and RGB rows with a transparency key at depths 8 and 16. The key spans one
pixel. `inuit-png-keyed` chooses the loop once per row, compares every byte
before dropping the low bytes and writes only the current pass's columns.
For 16-bit RGB it reads eight bytes and masks off the following sample.
The last pixel uses two overlapping four-byte reads inside its six bytes,
including when an Adam7 pass has only one pixel in a row.
Packed samples still use the palette. Opaque RGB8 and narrow RGB16 images
keep their Rust loop. For opaque RGB16 images at least 16 pixels wide,
`inuit-png-rgb16` reads the three high bytes of each six-byte pixel and
writes straight RGBA8 at the pass stride, without a key comparison.

On Apple Silicon, nine alternating pairs against `c83558b1` timed 20 full
release decodes per sample. Each 513 × 256 unfiltered fixture cycled through
the key, one-byte differences, white and black. Median CPU time fell from
970 to 575 µs for keyed grey8, 1,072 to 692 µs for grey16, 1,188 to 852 µs
for RGB8 and 1,215 to 1,106 µs for RGB16. The RGB16 ranges were 1,204–1,248
and 1,085–1,121 µs. Allocation requests were unchanged. These fixtures
exercise key matching, not typical photographic compression.

The first RGB16 loop slowed Linux x86-64 decoding. Against `63cd2440`,
the wide read reduced median CPU time on a 513 × 385 keyed image from
3.169 to 2.575 ms and its Adam7 counterpart from 2.954 to 2.361 ms in
12 rotated rounds. The 31 × 33 Adam7 case still trailed `c83558b1` by
4.3% on one core. On Apple Silicon, ten samples of ten decodes with
alternating key matches took 3.615 versus 3.356 ms per ordinary image
and 3.496 versus 3.194 ms per Adam7 image at 513 × 385.

### PNG alpha samples

[`inuit-png-grey`](../../inaug/image/png.in) expands opaque grey8 and grey16
rows when the image is at least 16 pixels wide, including short Adam7 passes.
Narrower images stay in Rust to avoid the call per row. The PNG library must
export this separate entry before the binding can use it.

[`inuit-png-alpha`](../../inaug/image/png.in) places grey-alpha and RGBA
pixels directly in the output row, skipping the columns of other Adam7
passes. It keeps straight alpha and the high byte of 16-bit samples, as
in [the libpng comparisons](../../crates/inuit-image/tests/png.rs). It needs
no new scratch. The Linux guest payload grew by 1,152 bytes. The same
17,664 rows passed at each of two relocation addresses.

Against the previous decoder,
12 alternating pairs on arm64 macOS reduced median CPU time for 513 × 256
RGBA8 Sub rows from 1,392 to 1,095 µs per image and Up rows from 1,186 to
834 µs. RGBA16 Sub **increased** from 1,859 to 1,939 µs. Each side decoded
and checked 30 images after two warmup pairs. On Linux x86-64, 100 pairs
at 780 × 1,688 reduced RGBA16 Sub, Up and unfiltered decode times by
13.5%, 17.3% and 25.0% respectively. These are full decodes, not row timings.

Packing the high bytes in pairs instead of shifting each channel separately
then reduced RGBA16 Sub from 1,915 to 1,851 µs in a separate 12-pair Mac run
against the first native conversion.
Both decoders used identical bindings. The three RGBA8 controls differed by
less than 1%. The guest conversion code shrank by 86 bytes and matched
12,544 strided row comparisons. This does not establish a win over Rust on Mac.

### Path masks

[`inuit_scene::path::rasterize`](../../crates/inuit-scene/src/path.rs) returns
one ordinary `BLIT` record and a packed mask page. The caller supplies the page
number, ink, pixel window and storage. Place the page at that number alongside
the glyph masks and keep its bytes alive until drawing finishes. A changed mask
needs a new page identity in a retained frame. No record or guest ABI changes.

[`path.in`](../../inaug/scene/path.in) reads moves, lines, quadratic and cubic curves
and closes. Start each contour with a move. Nonzero and even-odd fills close
open contours. Strokes have round caps and joins and only close explicitly.
Coordinates and stroke radii use quarter device pixels. The rasterizer samples
four points per pixel at the quarter and three-quarter positions. Curves use
16 equal parameter steps, so large curves may show straight sections. Each
interpolated coordinate rounds to the nearest quarter pixel. Halfway values
choose the even quarter so reflection and whole-pixel translation preserve
the flattened geometry. This rounding applies after command scaling. When all
controls lie on the segment between the endpoints, the rasterizer draws that
segment exactly and still counts 16 edges against both limits.

For each pixel row, both rasterizers move the edges that can reach either
sample height to the front of the existing edge buffer. Fills exclude the
upper numeric endpoint. Strokes include both endpoints and extend by their
radius. Reordering preserves winding sums and needs no extra scratch.

The clip window is `[left, top, width, height]` in whole device pixels. Supply
one byte per window pixel and one four-word edge per line or closing segment,
16 per curve. Coordinates and window edges must lie within ±4096 pixels.
The call rejects more than 4096 commands or a work estimate above 16,777,216,
calculated as `window area × (edge count + 1)`. Errors leave pixels untouched. The
[host and guest test](../../crates/inuit-abi/tests/inauguration-path-guest.rs)
compares coverage bytes and limits against Rust, and paints the host records.

An image can name a filled mask with `href="path:v1:M 0 0 L 12 0 L 0 12 Z"`
or `href={photo}`. Both [markup](../../examples/pictures/HrefMarkup.inui) and
[indentation](../../examples/pictures/Href.inui) use `=`. They lower to the
existing View IR 7 `src` or `srcBind`. Bindings can change from an asset to a
path and back. A conflicting source, unknown path version or invalid command
fails before drawing. No path goes to a file or network loader.

Give the image a width and height. The origin is its top left. Separate
absolute `M x y`, `L x y`, `Q cx cy x y`, `C ax ay bx by x y` and `Z` tokens
with whitespace. Coordinates are whole points within ±4096, rounded after
scaling to the nearest quarter device pixel, with ties away from zero. The
device limit still applies. The reader accepts at most 131072 bytes after the
prefix and 4096 commands. The image uses the foreground colour and nonzero
fill by default. In `style.classes`, `[fill-rule:evenodd]` cuts holes even when
both contours wind the same way. `[fill-rule:nonzero]` restores the default.
`[stroke-width:2px]` draws only the outline, centered on the path. The last
valid stroke width overrides the fill. Inuit rounds half the scaled width to
the nearest quarter device pixel and ignores radii outside 1–16384 quarter
pixels. The image bounds clip the outline. These classes leave ordinary
picture sources alone and require no change to View IR or the mask page.

`inuit-path-radius` converts stroke widths to quarter pixels. `inuit-path-extent`
rounds each device dimension to 1–4096 pixels before the scene looks up
shared coverage or allocates the mask. Before
rasterization, `inuit-path-edge-room` reserves sixteen edges per curve
and one per other command, including a possible closing edge for each move.
The [path comparison](../../crates/inuit-inaug/tests/path.rs) checks the
reservation at each command and compares complete fills and strokes with
Rust at 1×, 1.5× and 2×.

[`inuit-path-scale`](../../inaug/scene/path.in) scales all six coordinates in one
call per command. The [guest comparison](../../crates/inuit-abi/tests/inauguration-path-reader-guest.rs)
checks the command words against the Rust fallback at signed half ties,
adjacent fractional scales and the device limit. Invalid scales fail even
for a close command, which has no coordinates to draw.

Within one scene build, images reuse either of the last two installed path
masks when their scaled commands, paint and rounded mask dimensions match.
Each draw retains its own position, clip and colour. Hosts reuse dedicated
atlas slots and change the upload mark when coverage
changes. The guest keeps coverage in frame scratch and invalidates old path
draws on a rebuild. The [image tests](../../crates/inuit/tests/image_href.rs)
and [cache tests](../../crates/inuit-abi/tests/cache.rs) change geometry without
changing the image box.

### SVG pictures and glyphs

[Inauguration](../../inaug/image/svg.in) fits a viewBox to the picture or em
viewport with double precision. The [binding](../../crates/inuit-inaug/src/svg.rs)
borrows eight numbers for the box, target and alignment. It returns two scales
and two offsets without allocating. The XML reader parses the alignment names.
It reads up to six transform arguments into a fixed array and uses `libm` for
rotation and skew angles. Inauguration composes the parent and local affine
matrices in list order for shapes, groups, gradients and glyphs. Only the
origin receives the parent's translation. The [guest comparison](../../crates/inuit-abi/tests/inauguration-svg-guest.rs)
checks meet, slice, stretch and all ordered pairs of five transforms against Rust.

The [shape reader](../../crates/inuit-image/src/svg/path.rs) accepts numbers,
`px` and percentages for `rect`, `circle`, `ellipse` and `line` geometry.
Horizontal lengths use the viewBox width, vertical lengths its height and
circle radii its diagonal divided by √2. Without a viewBox the bases are
the unrounded picture dimensions or the glyph em square. A missing `rx` or
`ry` copies the other resolved length. Fitting, transforms and clipping happen
after resolution. This does not add nested viewports, root percentage sizes,
CSS expressions or percentages in path data, point lists or stroke width.

For ordinary decimal percentages the reader forms an exact integer product
and divides once. Dividing 7 by 100 first would move 7% of 6.25 just above
the 0.4375 scan sample. Both scaled integers must round-trip to the parsed
numbers, the product must fit within 2^53 and the divisor within 10^22.
Beyond those bounds the reader uses floating-point multiplication and
division, rejecting nonfinite results. The scan rules do not change.

For each gradient, Inauguration maps a unit line or circle to the endpoints
or centre and radius, then composes that axis with the parent transform.
Rust still parses the XML and inverts the result. Moving
the inverse into Inauguration slowed 128 small linear fills by 28–33% in
the freestanding x86-64 build. The guest checks 30 combinations of gradient
geometry and parent transforms, including zero radius, coincident endpoints
and overflow.

The path reader treats `M16 16Z` like `M16 16H16Z`: the closing segment
has zero length, so an active stroke paints a round or square cap but no
butt cap. A bare `M16 16` draws nothing ([SVG 2 §13.5.1](https://www.w3.org/TR/SVG2/painting.html#SpecifyingStrokePaint)).

For dashed strokes the reader reduces the signed offset modulo one cycle.
`inuit-svg-dash-phase` locates the starting dash or gap and its remaining
length once per shape. Odd lists run twice with reversed paint parity on the
second lap. The [stroker](../../crates/inuit-image/src/svg/stroke.rs) starts
each subpath at that phase, measures the flattened edges in local coordinates
and joins the first and last painted runs across a closed seam before widening.
Only the current run and the first run of a closed path need temporary storage.
The original 1,048,576 outline-point limit still covers the whole shape.
A separate limit of 1,048,576 transitions includes gaps and zero lengths;
the list holds at most 262,144 numbers. Unrepresentable progress fails.

The [dash fixture](../../crates/inuit-image/tests/fixtures/dashes.svg) uses
inherited `stroke-dasharray` and `stroke-dashoffset` in user units or `px`.
Both also accept percentages, including mixed lists and signed offsets.
They use the same unrounded normalized diagonal as circle radii, before
transforms and viewport fitting ([SVG 2 §8.9](https://www.w3.org/TR/SVG2/coords.html#Units)).
Nested `svg` subtrees remain unsupported, including numeric strokes.
`none` and all-zero lists keep a solid stroke. Only a painted stroke with
a nonzero dash cycle resolves its inherited offset. Other units and
non-scaling strokes are unsupported.

A dashed shape's unitless `pathLength` scales numbers and `px` by measured
length divided by author length, never the width or percentage distances.
For cycles with percentages, `inuit-svg-dash-cycle` converts the other spans
in place before phase reduction. A mixed cycle requiring an infinite numeric
span or offset returns `NotSupported`.
One pass sums the local flattened edges of all subpaths before transforms,
including closing edges but not moves. Curves follow the stroker's subdivision.
Each subpath restarts at the same calibrated phase. The attribute does not
inherit. A zero author length leaves zero spans alone and makes positive
non-percentage spans unbounded; a point-only shape retains its cap behavior. Negative or
malformed values fail only when a nonzero dash cycle uses them.

**Chromium 159 interoperability limit.** In `viewBox="0 0 112 16"`, the
normalized diagonal is 80. On `M8 8H104` with `pathLength="48"`, Inuit
renders `stroke-dasharray="10% 5%" stroke-dashoffset="5%"` like `8 4`
with offset `4` and no calibration, following [SVG 2 §9.6.1](https://www.w3.org/TR/SVG2/paths.html#PathLengthAttribute).
Chromium scales percentages too and matches `16 8` with offset `8` instead.

For numeric cycles Inuit normalizes the offset before scaling. With `pathLength="0"` and
`stroke-dasharray="2 1"`, `stroke-dashoffset="-1"` becomes 2, the start
of the unbounded gap. A butt-capped line stays blank. Chromium 159 paints
the same line solid.

The XML reader passes `inuit-svg-inherit` up to 64 pairs of gradient kind
and declared fields, nearest first. Inauguration picks one stop list and
the nearest declaration of each attribute. Linear and radial gradients
can share stops, units, transform and spread, but not axis coordinates.
The reader borrows the selected nodes without cloning their children.
The guest checks all 256 local masks against a different kind at depth two
and a matching kind at depth 64.

`inuit-svg-spread` folds each repeating or reflected position into the unit
interval before stop lookup. Reflection alternates direction on odd intervals;
repeat wraps negative positions toward the far end. The default `pad` needs
no conversion. The guest checks 144 signed positions and modes, including
adjacent doubles at the seams and the last exactly representable odd integer.

When the inverse linear gradient has zero horizontal slope, every pixel
in a scanline has the same colour. For spans wider than one pixel,
`inuit-svg-stop` searches the borrowed stop list once and interpolates all
four channels. The last stop at a repeated offset wins. Coverage and alpha
still apply per pixel. Pixels that need individual colours keep the inline
Rust sampler. The guest checks 804 combinations of stop
counts and positions, including both neighbours of each hard edge.

`inuit-svg-sparse` estimates the number of edges per row from the sum of
edge heights plus one row per edge. It keeps the original crossing order
when the estimate exceeds eight, the path has fewer than twelve edges or it
occupies fewer than eight rows. Otherwise `SvgSweep` sorts the existing
edge buffer by minimum y. `inuit-svg-edges` advances a three-word window
through it in row order. An edge enters at or before the last sample and
leaves when its upper endpoint is at or below the first sample. The window
remembers the next expiry, so tall edges need no repeated retirement scan.
Only crossings are sorted for winding, so the sweep can fill an expired
slot from the front of the window. Small paths and the Rust fallback still
test every edge. The guest checks the active set across 16 rows, including
coincident endpoints, negative coordinates and a gap before another contour.

An opaque horizontal gradient gives the same colour at a column on every
row. When each of eight sample lines crosses exactly two edges, the fully
covered columns form one interval, possibly empty. `inuit-svg-columns` probes
up to eight columns from either edge. If either search fails, the ordinary
pixel loop paints the row. This bounds the work for a narrow diagonal that
crosses a wide row. Otherwise the function intersects the fully covered
interval with the preceding row's.
The scan converter copies the overlap from the output itself and blends
the edges against the current background. A gap, a fragmented sample line
or a span no wider than one pixel clears the previous interval. The four
indices live on the stack.
The [guest test](../../crates/inuit-abi/tests/inauguration-svg-guest.rs) covers
all 153 start and end pairs in sixteen columns, including empty intervals.

For an opaque solid or an opaque row of a vertical gradient, `inuit-svg-row`
consumes the scan converter's eight-sample coverage in place. It skips holes,
stores fully covered pixels directly and blends fractional edges over prior
ink. The guest checks all 256 background alpha values, guards both buffers
and checks that no coverage survives into the next row. Translucent paint
keeps the Rust loop: sending every pixel through the edge calculation slowed
a 512 × 256 translucent rectangle over another layer on Mac.

SVG fills, strokes and gradient stops use the same [hex colour reader](../../inaug/scene/color.in)
as View IR. The [image tests](../../crates/inuit-image/tests/svg.rs) check all four
hex lengths, mixed case, channel order and malformed digits.
For `stop-color="currentColor"`, the XML reader supplies four borrowed
declarations, starting at the stop and ending at the SVG root. `inuit-svg-color`
skips absent, `inherit` and `unset` values and returns the nearest color or
the black default. The reader looks up the original `defs` only once per
paint and only when a stop needs it. The [guest test](../../crates/inuit-abi/tests/inauguration-svg-guest.rs)
compares all 2,401 combinations of seven declarations across four levels.

`inuit-svg-properties` reads flat inline SVG declarations in source order.
It returns borrowed byte ranges for a batch of names, with one priority bit
per name. The last `!important` declaration wins over ordinary values;
missing values fall back to presentation attributes. Shapes check display,
visibility and opacity together before requesting the ten paint properties.
Gradient stops request `stop-color`, `color` and `stop-opacity` together.
Only ASCII letters fold case: an embedded carriage return cannot match a
hyphen. The guest compares all three output ranges for 121 declaration pairs.

`inuit-svg-visible` resolves `visibility` before measuring or painting a shape.
Hidden and collapsed groups still pass their styles to children, which can
restore visibility. `display="none"` skips the whole subtree. The guest checks
ten declarations with both parent states. The picture and glyph regression
also puts a hidden rectangle 70,000 units away to catch inflated ink bounds.

Transparent solids, fully transparent gradients and zero-opacity fills or
strokes contribute no geometry to the glyph allocation. After rasterization,
`inuit-svg-ink` finds the first and last nonzero alpha, then searches only
outside the known horizontal span. RGB alone never counts as ink. The guest
compares all 4,096 masks on a 6×2 surface and each single-pixel position on
a 37×3 surface to exercise wide reads and odd strides.

### Reader identity

[`reader.in`](../../inaug/accessibility/reader.in) marks both sides of a duplicate key and
decides whether a matching action survives a data change. The [host](../../crates/inuit/src/reader.rs)
supplies the first sibling index of each typed key, including siblings that
drew nothing. Inauguration replaces each index with its uniqueness flag
after reading it. A duplicate clears only an earlier slot, so the two lists
share storage. One call per node tells the host which matching actions can
keep their handles: all on unchanged data, only distinct actions after a
fully keyed edit, or none when an enclosing key is missing or ambiguous.
The host compares names and events and owns the current tree's handles.
[The tests](../../crates/inuit/tests/accessibility.rs#L68-L119)
cover reordered, replaced and nested rows.

### Viewport visibility

[`viewport.in`](../../inaug/scene/viewport.in) imports `edge.in` to read each
packed `f32` and, through it, `math.in` for rectangle intersection. The scene uses the same
tests when reserving records and when drawing. `inuit-scene-offscreen` expands
the viewport for focus, overhang and shadow. `inuit-scene-visible` intersects
an exact clip or a box expanded for its effects. `inuit-scene-outside` checks
one axis with a font-size allowance for overflowing text and none for a glyph
mask. Touching an edge alone does not make a glyph visible.

The [Rust comparison](../../crates/inuit-scene/src/viewport.rs) also runs when
the library is absent or `Way::Rust` is selected. The linked test and guest
kind 26 share [the same cases](../../crates/inuit-scene/tests/common/viewport.rs),
including the bits of both intersections. A miss leaves the output untouched.

For rounded clips, the host and guest accessibility readers pass all four
clipped edges to `inuit-reader-pixels` in one call. A pixel centre on a near
edge counts and one on a far edge does not. Software counts complete viewport
pixels; the live host counts centres inside the viewport. The host still
rescans clipped projections and the guest intersects row spans. Both keep
the Rust calculation when the binding is unavailable or disabled.

### Projected triangle bounds

`inuit-scene-project-faces` in [viewport.in](../../inaug/scene/viewport.in)
loads one `MeshCamera` per batch from the box and three lens values. The
[binding](../../crates/inuit-inaug/src/viewport.rs) lends nine packed `f32`
coordinates and four output words per triangle. A face wholly outside the
depth interval gets four zeros. A near-plane crossing or projection overflow
leaves that face's unbounded edges untouched. Otherwise the function rounds
the projected bounds out and pads each edge by one pixel.

The [software path](../../crates/inuit-scene/src/mesh/raster.rs) uses these
edges to skip empty bands, with Rust arithmetic when the library is absent.
It packs at most 16 triangles at once, reusing 576 bytes of vertex storage.
[Guest kind 53](../../crates/inuit-abi/tests/inauguration-viewport-guest.rs)
checks seven projections in three vertex orders on both targets. The host
also checks adjacent empty and unbounded faces in the same batch. The guest
checks the words on either side of the output.

### Multiline fields compare pens on the nearest rows

[Field hit testing](../../crates/inuit-layout/src/lib.rs) includes the final
insertion point, even on an empty row after a newline. If the last visual
cell ends at the text length, it supplies that point directly. Otherwise
the cell with the greatest source end wins, with ties going to the last
such cell in visual order. When the outer cell
tops differ, `inuit-scene-field-rows` in [viewport.in](../../inaug/scene/viewport.in)
compares the target with that final row and each run of identical tops. It
returns two indices into the existing cells, covering every tied nearest row.
The final comparison still checks row distance before horizontal distance
and byte offset, since a farther row can sit between two equally close rows.
Without the library, or when the outer tops match, it compares all cells.
It also checks all cells if the nearest span starts with an attached mark:
a row made entirely of such marks has no insertion point of its own.
Mixed-direction single lines keep their separate visual stops.

Before reordering a multiline field, `inuit-layout-field-paragraphs` in
[rtl.in](../../inaug/layout/rtl.in) counts Unicode scalars, spaces and tabs,
paragraphs and paragraphs without ink. It borrows valid UTF-8. A run of
eight ASCII bytes above space or four Hebrew letters can pass in one read;
a partial word or a separator takes the scalar path.

The [binding](../../crates/inuit-inaug/src/rtl.rs) passes the measured glyph
count, compositions, visible rows and line count in four caller-owned words.
The same call compares those measurements with the text. It can keep the
logical stops, recover rows from glyph baselines or ask the shaper for the
measured ends. A soft wrap between adjacent spaces needs those ends: either
space could belong to the next row. The shaper still checks the font before
sharing a glyph. Without the library, [layout](../../crates/inuit-layout/src/rtl.rs)
makes the same choice. [Field tests](../../crates/inuit-layout/tests/audit_space_wrap.rs)
check the visual stop after a blank paragraph and a soft wrap.

[Field ordering](../../inaug/layout/rtl.in) reads the levels resolved by the
shaper. It reverses each level-2 run before reversing the enclosing group of
nonzero levels, so embedded digits keep their reading order. The Rust callback
`inuit_reverse_cells` reverses whole cells in place, including their glyph
ranges. The C name uses underscores because the Apple compiler converts
hyphens in imported names to underscores and the Linux compiler preserves them.
For a right-to-left line, `inuit-layout-rtl-origin` offsets the start
by the width of trailing spaces and tabs, including letter spacing. Rust still
positions the glyph spans and handles both operations without the library.

For a source byte, Rust's slice search selects the first containing cell
and locates the run boundaries needed for that direction.
`inuit-scene-mixed-pen` reads its direction and returns the stored edge
bits without floating-point arithmetic. At the start of an embedded number
it reads the far edge of the number. At the logical start of a reversed
group in a left-to-right paragraph, it uses the group's left edge, even
when two cells share that source byte. A tap still compares all visual
stops in Rust. [Field positions](../../crates/inuit-layout/tests/field_position.rs)
and the relocated guest's viewport cases check both boundaries.

### Inline links share one visual cell search

The [host and guest](../../crates/inuit-scene/src/transform.rs) map a tap
into the text's coordinate system. When linked, `inuit-scene-cell-at` in
[viewport.in](../../inaug/scene/viewport.in) returns the first matching cell
in storage order, or the cell count for a miss. Host cells already follow
visual order. For overlapping guest links with negative spacing, the scene
checks the rest of the mirrored group in visual order. Embedded digits and
Latin letters still read forward. Placement and measurement use the same
direction boundaries, so a Latin letter never kerns with punctuation in a
different directional run.
It adds the text origin to both edges before comparing. Subtracting it from
the pointer can round a tap on a shared edge into the preceding link.
When a tap falls at or below a cell's bottom, the search skips adjacent
cells with the same bottom bits. It resumes at the first different bottom,
even within a row: the clamp marker uses total height, which can round
differently from adding the row heights. The search requires no sorted edges.

The [binding](../../crates/inuit-inaug/src/viewport.rs) borrows the first
cell's left edge and the stride of the existing `inuit_text::Cell` array.
It copies no cells and allocates no scratch. The four edges and the four
query coordinates are packed `f32` values. `load32` reads them at byte
offsets 0, 4, 8 and 12. Indexing an `Int` pointer instead would step by a
machine word. The [test](../../crates/inuit-scene/tests/inauguration-viewport.rs)
covers overlaps, empty input and fractional boundaries on both axes.

### Picture rows share source columns

For an untransformed picture with square corners, the software painter
checks both extreme pixel centres for full coverage and rectangular clipping.
When at least 32 columns and eight rows are visible, `inuit-scene-picture-columns`
maps up to 64 centres at a time into the source picture. Rows reuse those
256 bytes on the stack. Rounded parents narrow each block with the same
row spans as rectangles. Clipping changes the first column, never the origin
or the order of the floating-point operations. Pictures with partial edges
and builds without the binding keep the point sampler and skip the buffer.

### Rounded clips use points for hits and spans for paint

`inuit-scene-clip-radii` resolves a node's active rounded clip radii before
hit testing, record reservation or clip-table emission. When clipping is
disabled it returns zero without reading corners or writing output. Otherwise
it uses explicit asymmetric corners when provided, falls back to the uniform
`corner_radius` when null, and writes the four binary32 values only if at least
one corner is strictly positive. All 312 combinations matched Rust on the
Mac and in QEMU, including signed zeros, subnormals, infinities and NaNs.
The guest also checks that a zero result leaves the output untouched.

`inuit-scene-rounded` tests a pointer against the selected corner. The box
excludes its right and bottom edges, but a point on the circular arc counts.
Equal radii skip the quadrant search. A square corner needs only the box
test, so an unrounded scroll parent never computes an arc distance.

For untransformed translucent rectangles at least 32 device columns wide,
the [software painter](../../crates/inuit-soft/src/lib.rs) calls
`inuit-scene-clip-row` once per rounded parent per row. Each call narrows
the same pair of column bounds, with the right bound excluded. An empty
span skips the row. If rounding makes an edge ambiguous, the painter keeps
the span so far and tests the remaining parents per pixel.

`column-centre` converts the column directly to `f32` and adds half a pixel.
The binding falls back to point sampling when the exclusive end exceeds
2²³. Below that limit every odd integer `2 * column + 1` fits exactly in
the 24-bit significand. All 8,388,608 Mac results matched half that integer
bit for bit, including the last centre at 8,388,607.5.

Guest cases 30, 31 and 55 compare points, spans and clip-radius resolution with Rust. The
[paint test](../../crates/inuit-soft/tests/paint.rs) compares the resulting
pixels with point sampling through nested clips without extra paint storage.

For [scroll reuse](pictures.md), `inuit-scene-scroll-interior` narrows four
caller-owned edges once per clip. It reads the rectangle and corner radii
as four `f32` values each and tests the signed displacements for nonzero
motion on each axis. A zero result means the intersection is empty. The painter applies
the actual displacement only after intersecting all parents. [Guest case
36](../../crates/inuit-abi/tests/inauguration-viewport-guest.rs) checks six
hand-calculated interiors against 129 starting rectangles each, including
negative edges and radii larger than half the shorter side.

On Linux x86-64, passing the original arrays and signed motion instead of
widening eight values and packing two flags cut median time per call from
168 to 129 ns over 12 alternating release pairs against `aa58f26`. Each
process ran 120 passes over 26,880 intersections on one CPU. Timings for
80 diagonal frames overlapped. The guest code section shrank by 432 bytes
without changing the padded image size or the fixup table size.

### A picture in its box and the rings of a border moved

Three functions of [`inuit-scene`](../../crates/inuit-scene/src/lib.rs) work on
numbers alone. `place` puts a picture into a box the way its class says:
stretched to the box, enlarged until the box is covered, or shrunk until it
fits. `ring_count` and `even` say how many rings a border of four widths draws.
They are written again in [`inaug/layout/fit.in`](../../inaug/layout/fit.in), bound by
[`fit.rs`](../../crates/inuit-inaug/src/fit.rs) and compared with the Rust by
[`inauguration-fit.rs`](../../crates/inuit-scene/tests/inauguration-fit.rs).
`place` uses `f32` arithmetic to centre the crop for `cover` or the image
for `contain`. Stretching needs no scale calculation. The binding copies
untouched fields as words to preserve their exact bits on host and guest.

| Function in `inaug/layout/fit.in` | Takes | Gives |
| --- | --- | --- |
| `inuit-scene-even` | four widths as bits | 1 when they are the same, and 0. |
| `inuit-scene-ring-count` | four widths as bits | 1 when they are the same, and otherwise how many are above zero. |
| `inuit-scene-place` | a way of placing, a box and a clip of four words each, the width and the height of a picture, a page and a radius | The record of the picture in sixteen words. The ways are 0 to stretch, 1 to cover and 2 to fit inside. |

**How it is checked.** The Rust's own functions are the measure. The cases are
in [`fit.rs`](../../crates/inuit-scene/tests/common/fit.rs): four widths from
the numbers at the edges; boxes, pictures, clips and radii on a small set of
corners, sizes and lengths, with each of the three ways; and patterns of bits
from a fixed seed. The Rust does not say which of a positive and a negative
zero `max` and `min` give, so a picture is left out when two zeros of different
signs meet in it. The test compares 1,725,398 calls. Only the calculated crop
or destination coordinates can differ in the encoding of a NaN.
Without the library the test prints one line and passes. The port had no fault;
a port that counts the rings of every border as one fails on its first list of
widths.

**In the code of the guest.**
[`inauguration-fit-guest.rs`](../../crates/inuit-abi/tests/inauguration-fit-guest.rs)
in `inuit-abi` compares the same cases as the compiler writes them for
`x86_64-unknown-none`. The harness reads a case of this piece in its kind 20.
One case in ten of those drawn from the seed is read: 176,644 cases.

On Apple silicon, `INUIT_GUEST_ARCH=1` ran all 176,644 cases through
Rosetta with no differences. Set `INUIT_INAUGURATION=required` to make
missing native libraries fail the build.

```sh
cargo test -p inuit-scene --test inauguration-fit -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-fit-guest -j 2 -- --nocapture
```

**Inuit places a picture and counts the rings of a border through
Inauguration** when the build has linked their library, by `place_through`,
`even_through` and `ring_count_through` in `inuit-scene/src/lib.rs`. The Rust
functions stay as they are, as the measure and as the way when nothing is
linked.

### The distance and the coverage of the painter moved, in software

Two functions of [`inuit-soft`](../../crates/inuit-soft/src/lib.rs) give what
the software path of a screen needs to draw a rounded edge. `distance` says how
far a point lies from the edge of a rounded rectangle, negative inside it and
positive outside it. `coverage` says how much of a pixel a surface covers at
that distance, from 0 to 255. They are written again in
[`inaug/layout/paint.in`](../../inaug/layout/paint.in), bound by
[`paint.rs`](../../crates/inuit-inaug/src/paint.rs) and compared with the Rust
by
[`inauguration-paint.rs`](../../crates/inuit-soft/tests/inauguration-paint.rs).
They add, take, multiply, divide and compare numbers of 32 bits, and take a
square root, all with [`inaug/layout/soft.in`](../../inaug/layout/soft.in). So everything is
a whole number: the file builds with the compiler installed on this Mac, and a
guest without a graphics processor can run it. When the build has linked their
library and numbers are computed in software, the painter draws the edge of
every rounded rectangle through them, by the functions `distance_through` and
`coverage_through` of `inuit-soft/src/lib.rs`. That is so in the guest, which
is x86_64 without SSE. Where the processor computes with numbers of 32 bits
the painter draws through the Rust, because of the cost below, until
Inauguration computes with such numbers. The Rust functions stay as they are,
as the measure of the part.

| Function in `inaug/layout/paint.in` | Takes | Gives |
| --- | --- | --- |
| `inuit-paint-distance` | a point, a rectangle and the radius of each corner, as bits of numbers | The bits of the distance of the point from the edge, in `out[0]`. |
| `inuit-paint-coverage` | a distance from an edge, as bits | How much of a pixel is covered, from 0 to 255, in `out[0]`. |

In Rust, `inuit-paint-distance` is `unsafe extern "C" fn(px: usize, py: usize, rect: *const usize, radii: *const usize, out: *mut usize) -> usize`.

The integer painter computes fractional coverage only within half a pixel
of the edge. At or beyond that distance the sign selects 255 inside and 0
outside, including infinities. Either sign of NaN gives 0. In the remaining
interval the rounded value lies between 0.5 and 255.5, so truncation alone
gives a byte. The transition tests below check both sides of all 255 steps.

The integer painter shares one minimum and maximum comparison in
`soft-extreme`. A magnitude above infinity identifies a NaN. Otherwise
the sign orders opposite signs, including the two zeros, and negative
numbers reverse the magnitude order. The strict comparison used to pick
a corner still treats both zeros as equal.

On the M5 Pro, 16 alternating release pairs against `86b46f0` took a
median 8.624 ms before and 7.689 ms after for the 780 × 1688 companion
paint (ranges 7.999–8.949 and 6.749–8.016 ms). Each pair drew the same
253 records with `Edges::Whole` forced, timed seven paints with `clock()`
after three warmups and compared every frame to Rust outside the timer.
All 16 pairs used less CPU time. In ten separate alternating pairs,
`/usr/bin/time -l` counted a median 1.623 billion instructions before and
1.445 billion after per process. Peak footprint ranges overlapped. This
measures the guest arithmetic on the Mac, not the default Mac painter or
display time.

The integer painter also skips the square root on straight edges under
the same bounds as the typed painter below. In 16 alternating Mac release
pairs, the median paired reduction in companion CPU paint time was 12.6%
(7.694 to 6.795 ms, ranges 6.992–8.093 and 5.870–6.957). Each process
timed 20 paints after three warmups and checked all bytes against Rust.
Median retired instructions per process fell from 3.225 to 2.898 billion.
Peak RSS ranges overlapped (23.40–23.53 and 23.33–23.49 MB).

On Linux `25b661e` with the typed shortcut, adding the integer shortcut
kept the flat guest at 1,081,344 bytes but added 512 bytes before padding.
QEMU matched Rust on 1,337,120 pixels across the companion, a shadow and
64 bordered circles. Paint scratch stayed at zero. Peak stack use rose
from 4,352 to 4,432 bytes. Flipping one reference byte failed the check.

**A rounding step can change the border.** The integer port uses
`inuit-soft-root` in `inaug/layout/soft.in`. The Rust reference uses
`libm::sqrtf`, with hardware instructions where available. For the
squared distance `0x427b014a`, both produce `0x40fd7d7f`. Rounding each
Newton step to 32 bits moved one byte of coverage between fill and border.

**How it is checked.** The Rust's own functions are the measure. The cases are
in [`paint.rs`](../../crates/inuit-soft/tests/common/paint.rs): the numbers at
their edges; both sides of every coverage transition, including points near
a rounded corner; a grid of points with rectangles and radii on a small set;
and three million patterns of bits from a fixed seed. The test compares 3,581,383
distances and 3,002,068 coverages, and finds no difference in any result. It
passes with the installed compiler and with the newer one. Without the library
the test prints one line and passes. The port had one fault: a NaN was taken
for a coverage of 255, where the Rust gives 0.

**In the code of the guest.**
[`inauguration-paint-guest.rs`](../../crates/inuit-abi/tests/inauguration-paint-guest.rs)
in `inuit-abi` compares the same cases as the compiler writes them for
`x86_64-unknown-none`. The harness reads a case of this piece in its kind 21. A
case with zeros of different signs among its numbers is left out, since the
Rust does not say which of them `max` and `min` give. One case in ten of those
drawn from the seed is read. All 624,206 cases run in the code of the guest
under QEMU with no difference. So the two functions of the painter run in a
guest without a graphics processor, as whole numbers.

**What it costs.** A frame of the previous companion fixture, 780 by 1688
pixels with 253 records, calls `distance` 11,894 times and `coverage` as many
times. In a release build on this Mac the Rust takes 1.3 ns and 0.7 ns for one
call, and Inauguration 1,200 ns and 226 ns. The cause is that Inauguration has
no number of 32 bits: every sum, product and comparison is a call in software,
and one addition takes 50.7 ns where the processor takes 1.09 ns. So the
`paint` stage of the bench example takes 0.5 ms through the Rust and from 18
to 22 ms through Inauguration for that screen, with `cargo run --release -p
inuit --example bench`. That is why the painter draws through Inauguration
only where numbers are computed in software. A test can ask for it anywhere
with [`inuit_inaug::choose`](../../crates/inuit-inaug/src/lib.rs).

```sh
cargo test -p inuit-soft --test inauguration-paint -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-paint-guest -j 2 -- --nocapture
cargo run --release -p inuit --example bench
```

### The edge of a rounded rectangle in numbers of 32 bits

The same two functions are written again in
[`inaug/scene/edge.in`](../../inaug/scene/edge.in), with the type `f32` as the Rust has
it: `inuit-edge-distance` and `inuit-edge-coverage`, bound by
[`edge.rs`](../../crates/inuit-inaug/src/edge.rs). They take and give numbers
of 32 bits through C. `inuit-math-sqrt` in `inaug/scene/math.in` widens the
input to `Float`, takes four Newton steps and rounds once to `f32`.
On Apple Silicon, calling `inuit-math-sqrt-bits` for every bit pattern from
`0x00000000` through `0x7f800000` matched `sqrtf` on all 2,139,095,041
inputs, including subnormals and positive infinity.

Inside the inset rectangle the larger signed offset gives the distance
before subtracting the radius. Beside a straight edge only one positive
offset contributes. For offsets from 2⁻⁶³ inclusive to 2⁶⁴ exclusive,
squaring and taking the square root returns the original `f32`. A release
probe compared `libm::sqrtf(x * x).to_bits()` with every bit pattern in
`0x20000000..0x5f800000` and matched all 1,065,353,216. Outside that range,
`0x1e800001` loses precision and `0x5f800000` squares to infinity. Those
cases and both sides of the cutoffs run on each axis in `common/paint.rs`.

**How it is checked.** [`inauguration-edge.rs`](../../crates/inuit-soft/tests/inauguration-edge.rs)
calls both through C on the cases of `common/paint.rs`, with every number
including an infinity, a NaN that is not quiet and the NaNs that operations
make, since the Rust and the port run here on the same processor. It compares
3,581,383 distances and 3,002,068 coverages, and every result is the same to
the bit. No case is left out: Rust calls the functions whose names end in
`-bits`, which take and give the 32 bits of each number as integers, so a NaN
that is not quiet crosses a call as it is, whatever compiler has the type `f32`.

In the code of the guest,
[`inauguration-edge-guest.rs`](../../crates/inuit-abi/tests/inauguration-edge-guest.rs)
runs kind 22 of the harness on the same cases. The harness checks that a NaN
fits in 32 bits and that its magnitude exceeds infinity. Testing the unsigned
word without masking its sign would accept any negative value as a NaN.
On this Mac, whose processor is of Arm, `distance` gives
`0x7fc00000` for an infinity less an infinity; the same
Rust, built for x86_64 and run under Rosetta, gives `0xffc00000`, which is
also what the code of the guest gives. So the harness accepts a NaN where the
Rust gives one, and every other word must be the same.

**Typed bounds.** The edge and viewport now use `f32.min` and `f32.max`
instead of testing NaN bits and branching in two comparison helpers. In the
M5 Pro viewport object, `otool -tvV` showed 9 direct calls in the distance
function instead of 16. `size` reported 65,292 bytes of text instead of
69,100. The flat x86_64 guest grew from 1,837,784 to 1,840,312 bytes. The
rounded clip, Geist and winding fixtures kept the same scratch and stack
use and matched all 230,400 pixels on the host, flat image and QEMU.

Against `7b06d97`, median CPU time for `inuit::software` with `Way::Numbers`
fell from 5.295 ms (4.931–5.456) to 3.592 ms (3.287–3.899). This is the
optional typed painter, not a speedup for the default Rust painter. Build
in release with `in 0.9.322` and `rust-way`, prepare the 253-record companion
frame once using Geist Regular at 390 × 844 points and 2×, then alternate
which binary runs first for eight pairs. Each process takes the median of
20 paints after three warmups, checking every buffer against `Way::Rust`
outside the timer. The Mac was shared with other builds.

**Reading only the selected radius.** The distance calculation now loads the
four rectangle words into locals, picks the corner before loading its radius
and uses `f32.abs` for both offsets. The only direct call left is the square
root. The Mac viewport text fell another 1,240 bytes to 64,052. Calling
`f32_from_bits` on an indexed load still fails with `in 0.9.322`, so each
conversion takes a named word.

In a fresh Linux pair the flat guest shrank by 480 bytes (1,840,360 to
1,839,880). Compare sizes within each pair because the build paths differ.
QEMU matched 633,066 edge and viewport cases. The same three fixtures kept
all 230,400 pixels and used 7,668, 41,367 and 105,064 bytes of scratch.
Each rejected a buffer one byte short without touching the guards.

The same eight-pair test measured 2.076 ms (2.043–2.123) at `ecd039c`
and 1.670 ms (1.645–1.688) with the direct loads. A separate run rotating
all four builds under load gave these CPU times. Compare within a run:
the Mac was also compiling the workspace during the four-way test.

| Companion software paint, eight runs each | Median | Range |
|---|---:|---:|
| Typed painter at `7b06d97` | 5.110 ms | 4.354–5.817 ms |
| Typed bounds at `ecd039c` | 3.429 ms | 3.145–3.937 ms |
| Typed bounds and direct loads | 2.812 ms | 2.532–3.171 ms |
| Rust control | 0.755 ms | 0.664–0.870 ms |

**Straight edges.** Against `25b661e`, skipping the square root on straight
sides and in the interior reduced companion paint CPU time in all 20
alternating Mac release pairs. The median paired reduction was 34.9%
(2.816 ms to 1.818 ms, ranges 2.495–2.936 and 1.631–1.978). Rust took
0.739 ms (0.662–0.788) and remains the desktop default. A second run of
16 pairs under `/usr/bin/time -l` measured a 34.2% paired reduction.
Median process peak RSS rose from 23,347,200 to 23,396,352 bytes with
overlapping ranges. Each paint matched all 5,266,560 reference bytes.

**Earlier compiler measurements.** Before the typed bounds change, the Mac
library used 1,819 instructions for `inuit-edge-distance`. Only 18 performed
arithmetic or comparisons: 7 differences, 4 products, 4 sums and 3 comparisons.
The compiler widened each operand, rounded the result back to 32 bits and
spilled values to the stack between lines. It rebuilt constants such as 0.5
with four instructions per use.

**Earlier frame costs.** In a release build on this Mac, while it was shared with
other work, the software path of the previous companion fixture, 780 by 1688
pixels with 253 records, took 769 µs at its shortest and 1,441 µs at its median
through the Rust over 40 frames. Through Inauguration in whole numbers it took
18,594 µs at its shortest and 21,184 µs at its median, and through Inauguration
in numbers of 32 bits 5,514 µs and 7,019 µs. The three ways gave the same
pixels. One distance costs about 350 ns and one coverage about 9 ns through
`inaug/scene/edge.in`, where the Rust takes 1.3 ns and 0.7 ns. In the code of the
guest, which computes every number in software, one distance costs about
5,800 ns in numbers of 32 bits and about 4,000 ns in whole numbers under
Rosetta, and one coverage about 390 ns and about 550 ns.

So the painter draws through the Rust on a processor with numbers of 32 bits,
as it did: through Inauguration in numbers of 32 bits the painting of a frame
would take from five to seven times longer. In a guest it draws through `inaug/layout/paint.in` in
whole numbers, where the distance costs less. A test can ask for the painter
in numbers of 32 bits with [`inuit_inaug::choose`](../../crates/inuit-inaug/src/lib.rs)
and `Way::Numbers`, and
[`crates/inuit/tests/drawn_both_ways.rs`](../../crates/inuit/tests/drawn_both_ways.rs)
draws every screen under `examples/` that way beside the other two ways: the
sixteen screens gave the same records and the same pixels in the three ways.

```sh
cargo test -p inuit-soft --test inauguration-edge -j 2 -- --nocapture
cargo test -p inuit-abi --test inauguration-edge-guest -j 2 -- --nocapture
```

### The core reads through Inauguration

The parts of `inuit-core` that work on bytes and on whole numbers were written
again in Inauguration and compared with the Rust, as the sections above say.
Until this step only the tests called them. Since it, Inuit calls each of them
where it called the Rust, when the build has linked its library:

- A colour is read from its text through `inaug/scene/color.in`, wherever a style, a
  class of a shadow or the colour of a placeholder names one. `rgba` and
  `alpha`, which take a colour apart and make one, stay in the Rust: a call
  through C for each would cost more than the arithmetic itself.
- A step of a binding is read, and a binding is told to be a plain path,
  through `inaug/data/binding.in`.
- The name of a node, the address of an item of a list and the path of a node
  are written through `inaug/data/address.in`. A join of more than eight pieces of
  text stays in the Rust, because the function of Inauguration takes eight.
- The hidden text of a field, and the caret among its marks, come through
  `inaug/input/mask.in`.
- A string of JSON is read through `inaug/data/json.in`. The arena it is read into
  is lent through `inaug/data/scratch.in`: every `alloc` and every `reset_to` of a
  [`Scratch`](../../crates/inuit-core/src/scratch.rs) calls the code of
  Inauguration. So `Scratch` has the layout of C, with its base, its end and
  its next free byte in a row, which is the order in which `inaug/data/scratch.in`
  takes an arena. The list that grows in an arena keeps its `push` in the
  Rust, since one call through C for every value pushed would cost more than
  the push.
- The new text of a field is written through `inaug/input/edit.in`. `insert`,
  `delete_backward`, `delete_forward` and `delete_grapheme` all end in one
  function of the Rust, which now lends `inuit-edit-insert` the range to
  replace and the text to put in its place. `boundary`, `move_caret` and
  `select_all` stay in the Rust, for the reason that `rgba` does.
- The JSON reader scans numbers through `inaug/data/number.in`, as
  [its section](#the-end-of-a-number-of-json-moved-with-numbers-of-64-bits)
  says.

In `inuit-layout` the children of a stack are shrunk through
[`inaug/layout/shrink.in`](../../inaug/layout/shrink.in) and in `inuit-anim` a spring is
sampled through [`inaug/animation/spring.in`](../../inaug/animation/spring.in). Their sections
follow.

**How a call is written.** The crate `inuit-inaug` gives the functions of a
library to a program that links it, and `None` to one that links none. Beside
each Rust function that has a double in Inauguration there is now a function
with the same name and `_through` at its end, as `color_through` is beside
`color::from_hex`. It calls the code of Inauguration and, when no library is
linked, the Rust function beside it. The Rust functions are not changed: they
stay as the measure of each comparison. The calls that lend a pointer are in
[`crates/inuit-core/src/through.rs`](../../crates/inuit-core/src/through.rs),
the one place in the core, beside the arena, where a pointer becomes a slice.

**How it is checked.** Each part is compared with the Rust on this Mac and in
the code of the guest, with the counts that its section gives.
[`crates/inuit-core/tests/editing_both_ways.rs`](../../crates/inuit-core/tests/editing_both_ways.rs)
edits the same fields through Inauguration and through the Rust in one program
and compares them: eleven texts with characters of one, two, three and four
bytes, a mark that follows a letter and a pair of flags, with the caret and
the anchor at every byte, inside a character and beyond the text, with seven
texts to put in. Each edit is made with one byte too little room, with exactly
enough and with room to spare. The text, the caret, the anchor, the size asked
for when the arena is too small and every byte of the arena afterwards are the
same: 20,753 edits of a field, among them 9,310 that had too little
room. [`drawn_both_ways.rs`](../../crates/inuit/tests/drawn_both_ways.rs)
draws every screen under `examples/` both ways, as
[below](#inuit-draws-through-the-parts-that-pass-in-both-places) says. Without the libraries the tests print one line and pass.

**What it costs.** In a release build on this Mac, while other builds ran on
it, a frame of the previous companion fixture, from the reading of its
context to its 253 records, took 44 µs through the Rust, 71 µs through
Inauguration with the five parts that were switched before, and 86 µs with
every part of this step. Each figure is the median of 200 frames, and the
medians moved by 4 µs from one run to the next. The arena alone made no
difference that those runs could see. The painter is not in these figures: it
draws through the Rust on a desktop.

### The end of a number of JSON moved, with numbers of 64 bits

The reader of JSON keeps the first digits of a number as a whole number, the
mantissa, and the place of its point as a power of ten, the scale. Its last
step makes a number of the mantissa and multiplies or divides it by ten as
many times as the scale says, at most four hundred. That step is written again
in [`inaug/data/number.in`](../../inaug/data/number.in) with numbers of 64 bits, each
step being one operation as it is in the Rust. So every result is the bit the
Rust gives on a processor that computes with such numbers as this one does.

`inuit-number-make` takes the mantissa, the scale and a sign, and writes the
bits of the number to a word the caller lends. It returns 1, or 0 when the
number is too large for its exponent, which the reader does not keep.
The binding accepts a 64-bit signed scale even though the JSON reader uses
32 bits. Zero retains its sign at every scale. Below −343 even the largest
unsigned word rounds to zero. Above 308 even one overflows. Inside those
bounds the reader steps toward zero without negating the scale, so the
minimum signed scale cannot overflow.
`inuit-number-of-word` gives the bits of the number nearest to a whole number,
which is what `as` does in the Rust.

The language has no other way to make a number of a whole number. `f64_from_word`,
`f64_from_int`, `to_f64` and `to_float` are unresolved symbols, `word as Float`
is an unresolved identifier, and `word * 1.0` is refused. At 2^52 consecutive
`Float` values differ by one. For a word below 2^52, placing it in the low
bits of that value and subtracting 2^52 recovers the word exactly. Larger
words take the same path in two 32-bit halves. Multiplying the upper half
by 2^32 is also exact. The sum of
the two is rounded once, to the nearest and, halfway
between two, to the one whose last bit is 0. A shift of a word of 64 bits moves
its sign down, as it does in the Rust for a number with a sign, so the upper
half is masked first. Without the mask, `2^63` became `-2^62`.

[`inaug/data/float.in`](../../inaug/data/float.in) makes the same number with whole
numbers alone, for a target that has no instruction for a number of 64 bits.
It costs much more on a desktop, so the reader does not call it there. Two
libraries cannot both import one file, since the tests link them into one
program, so `inaug/data/number.in` and `inaug/animation/spring.in` each make the conversion
under their own name.

Both functions use `to_bits` and `f64_from_bits` on a number of 64 bits, which
the compiler at `60f62d6d` has. The revision `cdfa540f` had them for numbers of
32 bits alone, as [What Inauguration could not do](#what-inauguration-could-not-do)
says, which is why the springs stayed in the Rust then.

[`crates/inuit-core/tests/inauguration-number.rs`](../../crates/inuit-core/tests/inauguration-number.rs)
calls `inuit-number-make` through C with the same mantissa, scale and sign as
the Rust, over the cases of
[`common/numbers.rs`](../../crates/inuit-core/tests/common/numbers.rs): the
mantissas and the scales at their edges, among the mantissas the numbers that
lie halfway between two numbers of 64 bits, every scale from which a number
can grow to the limit of its exponent, and 400,000 patterns of bits from a
fixed seed. It calls `inuit-number-of-word` on 1,003,311 whole numbers: the
small ones, every power of two with its neighbours, every number that lies
halfway between two numbers of 64 bits near the powers of two from 2^53, with
its neighbours, and a million patterns of bits, a quarter of them with few bits
set around the place where the rounding decides. Whether a number can be kept
and every bit of it, and every bit of every number made of a whole number, are
the same as the Rust gives: 402,026 numbers on this Mac.

The guest computes floating-point values in software. The number library
for `x86_64-unknown-none` uses no vector registers. Its only external symbol
is `memcmp`, which the guest already uses to compare borrowed text.
[`inauguration-number-guest.rs`](../../crates/inuit-abi/tests/inauguration-number-guest.rs)
runs the same cases of `inuit-number-make` there, one case in forty of those
drawn from the seed and every other case. Both tests also call the raw
binding at the minimum scale and check the bits of positive and negative
zero, bringing the guest total to 12,028 cases.

When linked, `inuit-number-scan` reads the sign, integer, fraction and exponent
directly from the borrowed bytes. It stops before the delimiter. The original
`inuit-number-read` entry still takes one word for the floating-point result.
The caller advances by the returned byte count. On
failure the reader leaves that word untouched and returns the complement of
the error offset. Rust adds the document position to that offset. It only
runs its own scanner when the native library is unavailable or disabled.
Live numeric conditions use the same reader but require a complete operand.
The guest test above also checks 75 text cases, including truncated spans,
signed zero, discarded digits, delimiters, error offsets and output guards.

The live model lends a second word, initially zero. In the same pass the
reader identifies plain integers from −2⁶³ through 2⁶⁴ − 1 with magnitude
at least 2⁵³. For one of these it returns a signed prefix in the second
word and the model borrows the original digits for labels and actions.
Fractions, exponents and out-of-range integers keep the floating-point
result. Geometry and public `Json` still use that result even for a wide
integer, including the reader's 19-digit rounding rule.

Every wide integer has at least sixteen digits. The prefix holds one plus
the digits before those sixteen, with the original sign. This distinguishes
the two signs even when all the digits fit in the last sixteen and leaves
zero for a float. It fits beside the model tag without growing the arena.
`inuit-number-order` compares the prefixes first, then the last sixteen
digits in decimal order, reversed for two negatives. For a mixed comparison,
`inuit-number-order-float` first checks the sign and exponent. Every float
in the overlapping range is a whole number. The reader recovers its exact
magnitude from the significand and compares it to the decimal magnitude
without rounding the integer. The [live condition tests](../../crates/inuit/tests/condition_methods.rs)
cover adjacent IDs, mixed operands and both ends of the range.

### The shrinking of the children of a stack moved

A stack that holds more than its room freezes at their minima the children that
cannot give up their share of the shortage, and divides what is left over among
the others again. `shrink_children` of
[`inuit-layout`](../../crates/inuit-layout/src/lib.rs) does this in numbers of 64
bits, so that a large factor times a size stays finite, and keeps the sizes as
numbers of 32 bits. It is written again in
[`inaug/layout/shrink.in`](../../inaug/layout/shrink.in).

`inuit-layout-shrink` takes the children as `count` triples of words: the size
of a child along the main axis, its minimum and its factor, each as the 32 bits
of a number in the low half of its word. It changes the size and the factor in
place, writes the shortage that is left to a word and returns 1. A typed
`Float` local widens each size and factor before multiplication. A typed
`f32` local rounds each share before subtraction. This order preserves the
Rust result even when the product would overflow a 32-bit float.

The pass that freezes children also sums the weights for the next round
in source order. This avoids a separate scan. Subtracting a very large
weight from the previous total instead could erase small siblings' shares.

The final pass reuses the original `f32` size for subtraction. Both the minimum check
and the final pass multiply the widened values before applying the fraction.
The minimum check subtracts the minimum in `f32` first, then widens that
difference for the comparison. For a child of size 1 with a minimum of
0.1, the `f32` difference equals a shortage of 0.9. Widening before the
subtraction would leave the child just above its minimum.

[`crates/inuit-layout/tests/inauguration-shrink.rs`](../../crates/inuit-layout/tests/inauguration-shrink.rs)
calls it through C on the same children and the same shortage as the Rust,
over the cases of
[`common/shrink.rs`](../../crates/inuit-layout/tests/common/shrink.rs): lists
of up to three identical children, the rounding case above, four asymmetric cases and 240,000 patterns
of bits from a fixed seed. The asymmetric cases force successive children to
reach their minima, exhaust the available space or leave five points unfilled.
Every size, every factor and the shortage that is left are the same as the
Rust gives, a NaN being the same as any NaN: 240,581 cases.

In the code of the guest, where the compiler computes a number of 64 bits in
software,
[`inauguration-shrink-guest.rs`](../../crates/inuit-abi/tests/inauguration-shrink-guest.rs)
compares 6,581 cases the same way and finds none that differs.

For up to eight children, `inuit-layout` lends the library a local array of
triples (192 bytes on a 64-bit target). The arena no longer retains a copy
after each pass. The [eight-child row](../../crates/inuit-layout/tests/shrink.rs)
used 2,976 bytes of layout scratch instead of 3,360 on the Mac. The nested
row used 2,368 instead of 2,656.

For more than eight flexible children, the placer borrows triples from
the arena. Each distribution copies the sizes back before visiting another
stack, so later measurements and sibling stacks can reuse the same buffer.
Only a larger request allocates another buffer. If it does not fit, Rust
handles that row and the previous buffer remains available for smaller rows.

### Small capped stacks share spare room in Inauguration

`inuit-layout-grow` takes the same triples with a maximum instead of a
minimum. It divides spare room by grow factor alone, freezes children that
reach their caps and recalculates the shares. During each freeze pass it
sums the remaining factors in child order for the next round. This saves
a separate scan and keeps small factors that would disappear if the
renderer subtracted a large factor from the rounded total.
The [host](../../crates/inuit-layout/tests/inauguration-shrink.rs)
and [guest](../../crates/inuit-abi/tests/inauguration-shrink-guest.rs) compare
all three words and the unused room against Rust for the same 2,653 cases.
These include subnormal factors, several rounds of freezing and a negative
rounding remainder.

`inuit-layout-share` takes floor, ceiling and grow factor for each child.
In a definite nonwrapping, nonscrolling stack, growers with `flexBasis: "0%"`
lend their intrinsic floors. Ordinary growers keep their bases and lend only
the space they can add. If clamping increases the total, freeze the floors;
if it decreases the total, freeze the ceilings. Redistribute until the shares
fit or all children freeze. A shortage cannot shrink a zero basis below its
floor. Row floors use the longest word through nested stacks of text and
fixed-width children. Other content, including grids, keeps its natural size.
The item's own preferred size caps this automatic floor. An explicit minimum,
even zero, replaces it. The eight local triples live outside recursive guest
placement, so ordinary stacks do not reserve them at every level.

When shrinking stacks longer than eight children, the renderer packs only
positive factors in child order. Up to eight shrinking children still fit
in the local array. The [17-child test](../../crates/inuit-layout/tests/shrink.rs)
freezes one of two flexible siblings at its limit and gives the other the
remaining space or shortage. On the Mac the shrinking row retained 5,716
bytes instead of 6,532, the same as an exact fit. Capped growth in stacks
longer than eight children stays in Rust. Packing eight growing children
out of nine took 4.892 µs per layout against 3.908 µs for Rust in nine
paired Linux release runs. Uncapped growth keeps its single Rust pass.

### The arithmetic of the springs moved

`sqrt`, `decay` and `sin_cos` of
[`inuit-anim`](../../crates/inuit-anim/src/math.rs), and the arithmetic of
`Spring::physical`, `Spring::duration`, `Spring::basis` and `Slot::sample`, are written again in
[`inaug/animation/spring.in`](../../inaug/animation/spring.in) with numbers of 64 bits, each step
being one operation as it is in the Rust. Every number comes and goes as the
64 bits of a whole number, in a register of whole numbers.

| Function | Takes | Gives |
| --- | --- | --- |
| `inuit-spring-sqrt` | one number | The square root of a number of zero or more. |
| `inuit-spring-physical` | stiffness, damping and four words | Writes stiffness, half damping, root gap and settling time. Returns 1 on success, 0 without writing on rejection. |
| `inuit-spring-duration` | seconds, bounce and four words | The same four parameters and status. Zero seconds gives four zeros. |
| `inuit-spring-decay` | one number | The exponential of its negative. |
| `inuit-spring-sin-cos` | one number and two words | The sine and the cosine, in the two words. Returns 1. |
| `inuit-spring-basis` | stiffness, half damping, root gap, time and two output words | Writes the two basis functions. Returns 1. |
| `inuit-spring-value` | starting value and velocity, target, three spring coefficients, time and two output words | Writes value and velocity. Returns 1. |
| `inuit-spring-sample` | eight segment words, clock, thirteen zero-initialized frame words and two output words | Rejects a nonfinite or early clock with 0. Otherwise returns 1 and writes position and velocity. |
| `inuit-spring-retarget` | old and proposed segments, thirteen initially zero curve-cache words per store, two output words | 0 keeps the old segment, 1 replaces it with the sampled position and velocity, 2 rejects the clock, 3 rejects a nonfinite value. |

`spring-round` rounds the exponent for decay and the quadrant for sine and
cosine. Both fit the same unsigned 32-bit conversion: decay returns zero at
708, so its largest rounded exponent is 1,021. `spring-part` uses the same
2^52 bias as the JSON reader to convert the result back to `Float`. The spring equations
use decimal literals. The C boundary still passes each `Float` as integer bits.

Sampling reuses one pair of words for sine and cosine, then the basis, then
position and velocity. Each stage reads both values before replacing them.
The Rust binding and guest harness check guards immediately after the pair.
Only constructors need four words. The language benchmark writes each sample
directly into its frame without a separate scratch buffer.

[`crates/inuit-anim/tests/inauguration-spring.rs`](../../crates/inuit-anim/tests/inauguration-spring.rs)
calls the five arithmetic functions through C on the same numbers as the Rust, over the cases
of [`common/springs.rs`](../../crates/inuit-anim/tests/common/springs.rs): the
numbers at their edges, springs that a program can ask for at times from
nothing to long after they rest, and 300,000 patterns of bits from a fixed
seed. Every result is the same to the bit as the Rust gives, a NaN being the
same as any NaN since the Rust does not say which one an operation makes:
300,156 calls.

In the code of the guest, where the compiler computes a number of 64 bits in
software,
[`inauguration-spring-guest.rs`](../../crates/inuit-abi/tests/inauguration-spring-guest.rs)
compares 7,656 arithmetic cases and 1,614 constructor trace points. The seeded
sample takes one group of five functions in forty so all five run. The trace
checks acceptance and settling time against the Rust constructors, then
compares position and velocity up to the last representable instant before
rest and at rest. It covers signed zero, nonfinite inputs, the phase limit
and both sides of critical damping.

[`springs_both_ways.rs`](../../crates/inuit-anim/tests/springs_both_ways.rs)
drives stores of springs through their public life, a target being set and
another replacing it while the spring moves, and samples each slot both ways.
Every value and every velocity is the same to the bit: 28,800 samples.

`motion::present` opens one `Store::samples_at` sampler per frame. Inauguration
checks the clock and handles start, rest and motion. Two curves fit in 104
bytes of caller storage, including the replacement index. Stiffness, half
damping, root gap and elapsed time must all match. Each property still uses
its own position, velocity and target. Nothing survives the frame. The guest
calls the sampler twice per valid trace point and guards the frame and result.
Individual `Store::sample` calls keep their Rust clock checks and call
`inuit-spring-value` only during motion. `Store::set_target` passes the old
and proposed segments to `inuit-spring-retarget`. The solver names each
loaded word before converting its bits, avoiding a function call per word.
It compares curve coefficients only when target and duration match. It still
samples a moving segment at the event time before deciding to keep it.

Nine alternating Mac release runs measured CPU time for `present` and a
checksum of every node position, excluding paint and display. With 32 stacks
and 64 axes over 3,000 frames, one shared bouncing curve took 15.72 µs
(15.50–16.16), down from 43.50 µs (43.10–45.46). Alternating two curves
took 16.28 instead of 38.40 µs. At rest there is no arithmetic to reuse:
12.56 rose to 13.29 µs. A single stack with two different curves rose from
1.09 to 1.16 µs. All position checksums matched. These comparisons use
Inauguration on both sides; builds without it use the Rust equations.

### Inuit draws through the parts that pass in both places

Every part below passes in the code of the guest. When the build has linked its
library, Inuit calls it where it called the Rust:

- `inuit-core` reads colours, the steps of a binding, the addresses of the items
  of a list, the hidden text of a field and the strings of JSON through
  Inauguration, lends its arena through it, writes the new text of a field and
  computes the end of a number of JSON through it, as
  [the core reads through Inauguration](#the-core-reads-through-inauguration)
  says. Five of these are written with whole numbers alone: the colours, the
  steps of a binding, the addresses, the hidden text and the editing.
- `inuit-core` reads a leading, a border and a radius through
  `inaug/layout/style.in`, and `inuit-layout` reads the gaps of a stack through it.
- `inuit-layout` aligns and justifies stacks and wrapped lines through `inaug/layout/layout.in`.
  Measurement sums line heights without storing lines. Placement saves the
  next child index, height and width before gaps at each break. The final
  line needs no record, so a row that fits uses no line storage. It shrinks
  the children of a stack through `inaug/layout/shrink.in`.
- `inuit-anim` samples its springs through `inaug/animation/spring.in`.
- `inuit-scene` places a picture and counts the rings of a border through
  `inaug/layout/fit.in`.
- `inuit-soft` draws the edge of a rounded rectangle through `inaug/layout/paint.in`
  where numbers are computed in software, which is the guest.
- The arithmetic in software, `inaug/layout/soft.in`, is called by the four others.

The Rust of every part stays where it is. It is the measure of the comparison
of that part, and it is called when the build has linked nothing.

**How the build decides.** [How it is built and checked](#how-it-is-built-and-checked)
says it. In four cases nothing is linked and the Rust is called:
`INUIT_INAUGURATION` is `off`, the compiler is not found, it has no static
library for the target, or it is not of the generation that has the type
`f32`. The build says which way it built. The simulator of
iOS, a device with iOS and Android are such targets today: for them the
compiler answers `native-target-not-implemented`, so Inuit draws with the Rust
there, as it does on a machine without the compiler.

**How a class is lent.** The binding lends the class as it is. The line-limit
reader checks the length before each word read. Other class readers use
`load8`. No reader needs padding after the class.

**Pictures.** [`crates/inuit/tests/drawn_both_ways.rs`](../../crates/inuit/tests/drawn_both_ways.rs)
draws every screen under `examples/` three times in one program: through the
Rust; through Inauguration everywhere, as a guest draws, with the edge of a
rounded rectangle in whole numbers; and, where `inaug/scene/edge.in` is linked,
through Inauguration with that edge in numbers of 32 bits. The records, as
sixteen words each, and every pixel of the software path are the same in the
three ways. On a Mac with a graphics device that has Metal, every pixel of
Metal is the same in the first two. Every host compares the wave in
`examples/emoji` across implementations. Only macOS also compares it with
the committed PNG, which uses Apple Color Emoji. Without the libraries the test
prints one line and passes. On this Mac, with the compiler at `60f62d6d`, the
sixteen screens under `examples/` gave 1,241 records that are the same, and
every pixel was the same with the software path in the three ways and with
Metal in the first two; none was refused.

The screens were also drawn by two builds of macOS from a clean checkout of
`6dbadfe` with the switch, one without the compiler and one with it, with
`inuit render`. The fourteen screens of that revision have the same bytes in
the two builds.

**The payload.** `scripts/inuit-payload.sh` builds the payload for the guest
from the same code. The build of `inuit-inaug` compiles the files of `inaug/`
for `x86_64-unknown-none`, where the compiler writes one relocatable object
under the name of each library. The build puts each object into an archive
with a table of its symbols, which is what the linker of cargo reads. The
manifest of the payload says which files of `inaug/` it holds and how many
functions their objects define. `scripts/inuit_payload.py` reads the table of
symbols of each archive that the build wrote, and fails when a function that
one of these objects defines is not a function of the image, or when the
image holds a function with a hyphen in its name and the build says it linked
none. It fails too when a member of an archive is cut short or ends before its
bytes do, and when the build names files of `inaug/` and no object of its
libraries defines a function: an image that held none could then pass as one
that held them. The tests of the checker are in
`scripts/test_audit_archive.py`, `scripts/test_audit_inventory.py` and
`scripts/test_payload_fixtures.py`. CI runs them before it builds the payload,
and the seven checks that `main` once made at every build are among them, so a
build of the payload checks the image alone. The bindings in Rust are not read for this, since they name only the
functions that Rust calls: by them an image that lost `soft-width` passed,
although `inaug/layout/soft.in` defines it. The checker reads what the build wrote from the one
folder that cargo names for the build script of `inuit-inaug` in its message
`build-script-executed`, since a build may keep the folder of an older build
beside it and the newest report is not always the one of the libraries just
built. It checks every rule before it writes the payload, the fixups and the
manifest, so an image that breaks one leaves the files of the last good image
as they were. The rules of the payload hold with that code: no
symbol from outside, no byte written at run, and no relocation that names a
symbol, because the compiler writes none in these objects. Built on `3c27024`
with these repairs, the compiler at `60f62d6d` and rustc 1.98.1, the payload
with the code of all eighteen files is 1,449,064 bytes, has 1,700 fixups, and
holds 168 functions that the objects define. Before, when the bindings in Rust
were counted, the manifest said 73. With `inaug/scene/edge.in` in it too, the payload
holds nineteen files and 180 functions, and is 1,468,936 bytes with 1,702
fixups. With `inaug/data/number.in`, `inaug/layout/shrink.in` and `inaug/animation/spring.in` in it
too, built on `de57573` with the work of this step, it holds twenty-two files
and 198 functions, and is 1,557,648 bytes with 1,728 fixups. Two helpers that
nothing needed were removed since, and it holds 197 functions in 1,557,376
bytes. The objects of those three files use no vector register, so the payload
keeps its rules with them. The payload has not been run in a guest.

**What it costs.** The painter draws through the Rust on a processor with
numbers of 32 bits, so its time does not change: the `paint` stage of the
companion screen took from 0.43 to 0.50 ms through the Rust on `6dbadfe`, and
from 0.47 to 0.49 ms on `6dbadfe` with the switch. The other parts are called through C for
every class and every node. In the same runs the `layout` stage took from 33 to
40 µs through the Rust and from 84 to 91 µs through Inauguration, and the
`lower`, `read` and `records` stages showed no difference that the load of
this Mac did not explain.

**The stack.** A screen nested deeply needs more stack through Inauguration,
because the function of the layout that places a node calls other code where it
computed before. [The stack](abi.md#stack) has the measures.

**Continuous integration.** The workflow in `.github/workflows/ci.yml` installs
the compiler before it builds, so that CI tests the path through Inauguration.
No release of Inauguration has a compiler of the generation the files need, so
macOS ARM64 builds the compiler at `60f62d6d`. Linux x86_64 uses `f65ca486`,
which includes [the ELF export fix](https://github.com/softwarecorporation/inauguration/pull/793).
The older compiler built the guest libraries but exported only `main` on
host Linux, so the host tests passed using Rust.
Both jobs set `INUIT_INAUGURATION=required` so a missing compiler, a skipped
library or an unlinked source fails the build, including the Linux guest build.
Windows sets `INUIT_INAUGURATION=off` to exercise the Rust fallback.

**Target word size.** The [build script](../../crates/inuit-inaug/build.rs)
selects Rust on targets without 64-bit pointers, including Android ARMv7.
`INUIT_INAUGURATION=required` rejects that fallback. The [JSON reader](../../inaug/data/json.in),
[address formatter](../../inaug/data/address.in) and [password mask](../../inaug/input/mask.in)
report short allocations as `[0, bytes_needed]`. They index the second word
as `out[1]` because a byte offset of eight would skip both words on ARMv7.
[Motion](../../inaug/animation/motion.in) indexes each [translation](../../crates/inuit-inaug/src/motion.rs)
as four words, so the second record starts at word four (byte 16 on ARMv7,
byte 32 on 64-bit targets). Inauguration matches the entire borrowed path.
It checks lengths, shared pointers and the first byte before calling `memcmp`
for longer paths that start alike. Only the low 32 bits of the C result count.

Before enabling ARMv7, check these contracts against Rust:

1. Start with [reader identity](../../inaug/accessibility/reader.in). Place guards
   on both sides of four-byte slots. Check empty input and verify that keys
   `[0, UINT32_MAX, 2, 0]` produce `[0, 0, 1, 0]` without touching the guards.
   Use native words for pointers, lengths, indices, run starts, arena fields
   and `usize` or `isize` fields in edit reports.
2. Check saturated allocation sizes at the target word limit. [Scratch](../../inaug/data/scratch.in)
   detects carry without a fixed shift. [List capacity](../../inaug/data/list.in)
   uses 16-bit halves on 32-bit targets and 32-bit halves on 64-bit targets.
   Address formatting handles the unsigned high bit on the first division
   only. All remaining digits fit in a signed word. The
   password mask refuses a slice longer than `isize::MAX` but reports the
   exact required bytes, including the used prefix, up to `usize::MAX`.
3. Give [hex colours](../../inaug/scene/color.in) an explicit `i64` accumulator
   and return type, including alpha expansion for short forms. `#fff`, `#ffff`,
   `#ffffff` and `#ffffffff` must all return 4294967295, distinct from invalid
   input (`-1`). The [binding](../../crates/inuit-inaug/src/color.rs) also
   expects `i64` arguments and results for `rgba` and `alpha`. Preserve wide
   clock, float, number, path and spring arithmetic. [Software multiplication](../../inaug/layout/soft.in)
   must widen both 24-bit significands before multiplying and keep the 48-bit
   product through `soft-finish`. Check fixed record strides separately: 56 bytes
   for `PathCommand` and 64 bytes for packed scene records.
4. Treat [decimal limbs](../../inaug/layout/decimal.in) as unsigned 32-bit
   values. Widen before multiplying or combining a remainder with the next
   limb for division. `decimal-raise` and `decimal-drop` mask off sign
   extension. Doubling `0x80000000` now leaves a low limb of zero and a
   carry of one. `decimal-bits` recognizes bit 31 before searching the
   remaining range, so it cannot loop on a negative word. These helpers
   passed in isolation on Cortex-A9. Rounding reads only the low limb
   after the shift. On ARMv7 the remaining wide operations are the product
   in `decimal-step`, the dividend in `decimal-divide` and the exponent
   and place calculation in `inuit-decimal-read`.

**Building Inuit from source.** A machine
without the compiler builds Inuit as before, with the Rust. A machine that has
the compiler builds the code of `inaug/` for its target and draws through it
where the target has a static library. `INUIT_INAUGURATION=off` makes such a
machine build with the Rust. Nothing in the result depends on the way: the
comparisons above find every number, every record and every pixel the same,
and a screen that the two ways refuse is refused for the same reason.

**Four targets** were built from a clean checkout of `6dbadfe` with the
switch and with rustc 1.98.1, each once without `in` on the PATH and once with the compiler
`f771dbe2` in `~/.cargo/bin`:

| Target | What was built | Without the compiler | With the compiler |
| --- | --- | --- | --- |
| `aarch64-apple-darwin` | `inuit`, the library and the commands | Built with the Rust | Built, with the 18 files of `inaug/` linked |
| `aarch64-apple-ios-sim` | `inuit-ios` | Built with the Rust | Built with the Rust: the compiler has no static library for the target |
| `aarch64-apple-ios` | `inuit-ios` | Built with the Rust | Built with the Rust: the compiler has no static library for the target |
| `aarch64-linux-android` | `inuit-android`, checked with the compiler of the NDK | Built with the Rust | Built with the Rust: the compiler has no static library for the target |

In every build the warning of `inuit-inaug` says which way it built. The Rust
of a switched part has not been removed, and no part that needs a compiler with
numbers of 32 bits has been switched, so a program may pin any commit of `main`
and need the compiler for nothing. The parts that compute with numbers of 64
bits, which are the end of a number of JSON, the shrinking of the children of a
stack and the springs, are switched too: the compiler at `60f62d6d` computes
such a number in one instruction, so they need no arithmetic in software. They
are not free, as the two sections above say. A machine without the compiler
calls their Rust.

### What Inauguration could not do

**For the Mac it cannot load or store one byte.** These two functions are the
smallest example:

```in
fn peek(addr: Int) -> Int {
  return load8(addr);
}

fn poke(addr: Int, value: Int) -> Int {
  store8(addr, value);
  return 0;
}
```

Compiled for the Mac with the command above, Inauguration `0.9.322` exits
with 0 and reports `"success": true` and `"reason_code": "native-object-subset"`.
The object it writes does not contain a load or a store: `nm` shows `U _load8`
and `U _store8`, and each call is a branch to a symbol that nothing provides. A
program in C that calls `peek` cannot be linked:

```text
Undefined symbols for architecture arm64:
  "_load8", referenced from:
      _peek in libbytes.a[2](main.o)
  "_store8", referenced from:
      _poke in libbytes.a[2](main.o)
ld: symbol(s) not found for architecture arm64
```

What the compiler has for this target is a load and a store of eight bytes at
an address. The functions of `edit.in` that write a new text use that store and
write in words of eight bytes, which is why the room is counted in words. To
read a byte, and to write the new text of the entry of the guest, `edit.in`
calls `load8` and `store8`. For `x86_64-unknown-none` they are instructions.
Until the revision `0ed6b598` the crate `inuit-inaug` lent these two functions
from Rust, from its root, to every library that called them. The revision
`0ed6b598` loads and stores one byte by an instruction on the Mac, and so does
`60f62d6d`: `load8` becomes `ldrb` and `store8` becomes `strb`, and the object
of the smallest example has no symbol undefined. The lending is removed. The
tests of `inuit-core` link the libraries with nothing lent, and no test binary
names `load8` or `store8` as undefined.

**A call from one function to another does not survive every linking.** The
compiler writes a call between two functions of the library as a branch at a
fixed distance, and records nothing for the linker to repair. The library works
while the linker keeps its functions where the compiler put them. Rust links a
test with the linker's dead stripping, which removes a function that nothing
outside the library names, and the calls then land in other code. This is the
smallest example:

```in
fn twice(x: Int) -> Int {
  return double(x);
}

fn double(x: Int) -> Int {
  let total: Int = 0;
  let i: Int = 0;
  while i < 2 {
    total = total + x;
    i = i + 1;
  }
  return total;
}
```

Compiled with the command above, the object holds `_double` and `_twice`, and
`twice` calls `double` with a branch to a fixed distance. A program in C that
prints `twice(21)` gives this:

```text
twice(21) returned 42      linked as usual
Illegal instruction: 4     linked with -dead_strip, as Rust links a test
twice(21) returned 42      linked with -dead_strip -Wl,-u,_double
```

In the second program `_double` is gone, and the branch in `twice` ends in
another function. Until the revision `0ed6b598` every binding in `inuit-inaug`
held a pointer to each function of its library, so that the linker kept them
all where the compiler put them. The revision `0ed6b598` records a relocation
at each call on the Mac, and so does `60f62d6d`: the smallest example gives
`ARM64_RELOC_BRANCH26` against `_double`. The pointers are removed, and the
comparisons pass with nothing lent to the linker. For `x86_64-unknown-none`
a call is still a branch to a fixed distance, and nothing there removes a
function: the payload is linked as a whole and the harness of the guest reads
the whole object.

**On the Mac a call loses its first argument when its second argument is a
call.** The compiler computes the first argument, then evaluates the second, and
that call overwrites the register that held the first. This is the smallest
example:

```in
fn put(out: Int, at: Int, from: Int) -> Int {
  store8(out + at, load8(from));
  return 0;
}
```

In the object, `load8` is called and its result is moved into the register of
the second argument. Then `store8` is called with that result still in the
register of the first, so it stores the byte it read at the address of that
byte. The entry of the guest crashed in its first copy on this Mac. Until the
revision `0ed6b598` every such call read its first argument into a named place
first: eight places in `address.in`, `decimal.in`, `edit.in`, `hidden.in`,
`json.in`, `list.in`, `mask.in` and `soft.in`. The compiler installed on this
Mac, `60f62d6d`, keeps the argument, so each is one call again, and the
comparisons of those files pass on the Mac and in the code of the guest. The
compiler of the guest's target always evaluated both arguments correctly.

**A library cannot hold read-only data.** The names of the keys are tables in
the Rust. This is the smallest example of a table in Inauguration:

```in
var limit: Int = 5;

fn read() -> Int {
  return limit;
}
```

Compiled for the Mac with the command above, Inauguration `0.9.322` refuses it
with `"success": false` and this message:

```text
native-target-not-implemented: target `aarch64-apple-darwin` with linkage `staticlib` is not implemented by the owned backend
```

An array (`var table: [Int] = [1, 2, 3];`) and a structure with values at the
start were refused with the same message.

For `x86_64-unknown-none` all three compile with `"success": true`. The object
then holds a `.data` section beside `.text`, and its code holds a relocation
that names it: `R_X86_64_64` against `.data`, in the instruction that reads the
variable, which takes its address as a constant. So the object is no longer
code that can be loaded anywhere and run: something must tell it where its data
lies. The harness copies `.text` alone, and the payload of the guest has no
step that applies a relocation. Until the compiler has another way, the names of
the keys are constants of the code, which does not scale to a table of Unicode
or of a font.

Three more things were seen:

- **A function takes about a kilobyte of the stack on Arm, whatever it
  needs.** `byte-at` takes 1,072 bytes and `replace` 1,232, so an insertion goes
  through 4,560 bytes of stack. On `x86_64` a function takes from 72 to 416
  bytes, and an insertion goes through 952.
- **The name of a function keeps the hyphens of the language.** The library
  exports `_inuit-edit-insert`, and a name with a hyphen is not a name in C.
  Rust gives the name with `#[link_name]`, as `inuit-inaug` does.
- **A function can be called from Rust and from C.** The compiler uses only the
  registers `x0` to `x15`, `x29` and `x30`, which a caller does not expect to
  survive a call. The ninth and the tenth argument arrive on the stack, as the
  C calling convention of the machine says.

**The guest's target builds the code too.** The same command with
`--target-triple x86_64-unknown-none`, the target of Space's guest, ends with
0 and `"success": true`, with the reason code
`native-x86_64-unknown-none-freestanding`. The file it writes is named
`libinuit-edit.a`, and it is not an archive but one ELF object, which `ar`
refuses with `Inappropriate file type or format`. The object holds the ten
functions and nothing undefined. It has no relocation, no instruction for the
vector registers and no address to repair when it is loaded elsewhere, because
its 19 calls are branches to fixed distances. So the guest can link it only as
one piece whose functions stay together.

On that target the compiler has a load and a store of one byte: `load8` becomes
`movzbq (%rcx), %rax` and `store8` becomes `movb %sil, (%rdi)`. The first gap
above belongs to the targets of Arm alone. For `aarch64-unknown-none` the two
functions that use them are refused with `native-target-not-implemented: target
`aarch64-unknown-none` with linkage `staticlib` is not implemented by the
owned backend`, while `edit.in` builds there. One file serves the Mac and the
guest, so `edit.in` reads and writes words of eight bytes on both.

The object linked alone with the flags of `scripts/inuit-payload.sh` gives an
image with no symbol undefined and no relocation. `scripts/inuit_payload.py`
refuses that image because the five functions of the guest's interface are
not in it, and refuses the raw object with `the image is not
position-independent`. The code has not run in the guest. The payload of today
is all Rust, and the object would have to be linked into it behind the guest's
interface.

**A number of 64 bits cannot be taken to its bits, or made from them.** The
arithmetic of the springs in
[`inuit-anim`](../../crates/inuit-anim/src/math.rs) takes a number of 64 bits to
its bits for a first estimate of a square root, and makes one from bits to scale
a series. These are the smallest examples, which Inauguration `cdfa540f`
refuses:

```in
fn probe-to(value: Float) -> Int {
  return value.to_bits();
}

fn probe-from(bits: Int) -> Float {
  return f64_from_bits(bits);
}
```

Each ends with `"success": false` and the reason code `verify-unresolved-symbol`:
`unresolved function call `__method__to_bits` in `probe-to`` for the first and
`unresolved function call `f64_from_bits` in `probe-from`` for the second. The
type `f32` has both.

The compiler at `60f62d6d` has both for a number of 64 bits.
[`inaug/animation/spring.in`](../../inaug/animation/spring.in) and
[`inaug/data/number.in`](../../inaug/data/number.in) are built with them and pass their
comparisons on this Mac and in the code of the guest. So the arithmetic of the
springs no longer stays in the Rust, and Inuit samples its springs through
[`inaug/animation/spring.in`](#the-arithmetic-of-the-springs-moved).

A number made from a word that was just loaded is still refused, for 64 bits
as for 32. This is the smallest example:

```in
fn probe(pair: Int, out: Int) -> Int {
  out[0] = f64_from_bits(pair[0]).to_bits();
  return 1;
}
```

Compiled for the Mac, it ends with `"success": false` and this message:

```text
native-target-not-implemented: target `aarch64-apple-darwin` with linkage `staticlib` could not be emitted by the owned backend; backend: native-lower: entry function `probe` unsupported: native-lower: IEEE bit conversion needs its canonical source type
```

A name for the word first makes it build: `let first = pair[0];` and then
`f64_from_bits(first)`. The files lend the word a name.

**A whole number cannot be made a number, nor a number of 32 bits one of 64
bits.** The language has `f64_from_bits` and `f32_from_bits`, and nothing that
takes a whole number to a number or a number of 32 bits to one of 64 bits.
These are the smallest examples, which the compiler at `60f62d6d` refuses for
the Mac:

```in
fn probe(word: Int, one: Float) -> Float {
  return f64_from_word(word);
}
```

`f64_from_word`, `f64_from_int`, `word.to_f64()` and `word.to_float()` all end
with `"success": false` and the reason code `verify-unresolved-symbol`, as
`unresolved function call `f64_from_word``; `word as Float` is `unresolved
identifier `word as Float``; and `word * one`, with `one` a number, is
`verify-type-mismatch`: `binary operand in `inuit-probe` expected Float, got
Int`. For a number of 32 bits, `value.to_f64()` is `unresolved function call
`f32-to_f64`` and `value as f32` is `unresolved identifier`. A sum of a number
of 32 bits and one of 64 bits is accepted, but its result has no `to_bits`, so
what rounding it applies was not found.

So [`inaug/data/number.in`](../../inaug/data/number.in) makes a number of a whole number
with arithmetic alone, as [its section](#the-end-of-a-number-of-json-moved-with-numbers-of-64-bits)
says. In [`inaug/layout/shrink.in`](../../inaug/layout/shrink.in), typed local
bindings work where explicit cast expressions failed. The compiler converts
between `f32` and `Float` without a manual exponent or rounding calculation.

**A shift by 64 places or more turns around.** The count of a shift is taken
modulo 64, as the instruction of the machine does, and nothing is refused.
This is the smallest example, which builds:

```in
fn probe(out: Int) -> Int {
  out[0] = (1 << 52) >> 113;
  out[1] = 1 << 64;
  return 1;
}
```

Called from C, it writes 8 and 1: `113` is taken as `49`, and `64` as `0`. In
the Rust both shifts overflow, and a debug build stops on the first. So the
first `shrink-narrow` turned a number near 2^-209, which is 0 as a number of
32 bits, into 76 times the smallest one, and a child that could not shrink lost
more than it had. Typed conversion removes that shift altogether.

### What a newer compiler gives

The revision `0ed6b598` of Inauguration, on the branch
`inuit-compiler-f32-c-abi`, was built under a folder of its own on this Mac,
from the committed revision, and put first on the PATH for a build of Inuit. The
compiler installed on this Mac stayed `0.9.322`. The new build says `in 0.9.322`
as well, so the two are told apart by where they are, not by their number. What
follows was tried on Inuit's own files with that build.

- **A byte is loaded and stored by an instruction on the Mac.** The original edit port
  built with no symbol undefined, where `0.9.322` left `load8` and `store8`
  to be lent. The object holds instructions that load and store one byte.
- **A call between two functions of a library is a relocation.** The object of
  `inaug/data/binding.in` records a relocation at each call. A program in Rust that
  names only its two public functions, and lets the linker remove the code
  that nothing names, keeps the five helpers and gives the right answers. With
  `0.9.322` the same program ends in other code.
- **A call keeps its first argument when its second is a call.**
  `store8(out + at, load8(from))` writes the byte it read.
- **A number of 32 bits is computed as the Rust computes it.** Fifteen
  operations on `f32` were compared with the Rust on 200,000 pairs of bits,
  3,000,000 results in all, on both sides of zero and with the numbers at the
  edges: addition, subtraction, multiplication, division, the rounding to a
  whole number, `abs`, `min`, `max`, the conversions to whole numbers and the
  comparisons. No result differs, except in 18 cases where `min` or `max` takes
  two numbers that are not numbers: there the Rust does not promise which of the
  two it gives, and two programs in the Rust gave different answers.
- **Every piece builds with it and passes.** With the libraries of all eleven
  files built by that compiler, the eleven comparisons on this Mac give the
  same counts as before and no difference. In the code of the guest, with the
  objects it writes for `x86_64-unknown-none`, the ten comparisons give the same
  counts and no difference.

The revision `cdfa540f`, the second on that branch, was built under the same
folder. It passes a number of 32 bits between native code and C in a register
of floats.

- **A function of `inaug/scene/math.in` can be called from Rust as the function of
  the Rust is**, through `extern "C"`, with a number of 32 bits as each argument
  and as the result. That holds for a function of three numbers, and for
  `inuit-math-intersect`, which takes eight and a pointer and gives a whole
  number. The test then compared 15,635,574 calls and found no difference. Rust
  calls the functions that take the bits as integers since, as [the arithmetic
  of rectangles](#the-arithmetic-of-rectangles-and-of-rounding-moved-too-on-a-newer-compiler)
  says, so that no binding needs this.
- **A NaN that is not quiet is made quiet on both sides of the call.** This is
  the smallest example:

  ```in
  fn probe(value: f32) -> f32 {
    return value;
  }
  ```

  Compiled for `aarch64-apple-darwin` and called from C with the bits
  `0x7f800001`, it gives `0x7fc00001`. The entry of the function holds
  `fcvt d0, s0` and its exit holds `fcvt s0, d0`, and each sets the bit that
  makes a NaN quiet. In a function that takes the bits as integers the compiler
  builds the number of 64 bits from them itself, and such a number stays as it
  is. So 83,808 calls were left out on this Mac while the test called the
  functions that take numbers, as [above](#the-arithmetic-of-rectangles-and-of-rounding-moved-too-on-a-newer-compiler).
- **Every file builds with it and passes.** The eighteen files of `inaug/`
  build, and their comparisons pass on this Mac with the counts that their
  sections give. In the code of the guest they pass for every piece that has
  run there.

Three things are still open in both revisions, and none of them is new:

- `aarch64-unknown-none` refuses `load8` and `store8`.
- A library cannot hold read-only data, as above.
- The object for `x86_64-unknown-none` uses the vector registers. Space's guest
  has none, so the arithmetic of a number of JSON, which is written with whole
  numbers, is what a guest can run for a number. The compiler at `60f62d6d`
  computes a number of 64 bits for that target in software: the objects of
  `inaug/data/number.in`, `inaug/layout/shrink.in` and `inaug/animation/spring.in` use no vector
  register and no symbol from outside, and they pass their comparisons in the
  code of the guest. A number of 32 bits is not there yet.

Until that compiler, or a later one, is installed in place of `0.9.322`, the
bindings keep what they lend and name for `0.9.322`, and the libraries of
Inuit's repository are built with `0.9.322`, except `inaug/scene/math.in`.

## What Inauguration needs before a drawing of Inuit can move

In the order in which each blocks the work:

1. **32-bit floats as the machine has them**: arithmetic, conversion between
   the bits of a float and a whole number, rounding to a whole number, and
   comparison, with the result of each step the same to the last bit as Rust
   gives. Inuit's pictures are compared pixel by pixel, so an approximation
   is not enough. The revision `0ed6b598` gives this for `aarch64-apple-darwin`
   and for `x86_64-unknown-none`, as [above](#what-a-newer-compiler-gives).
   The compiler installed on this Mac is still `0.9.322`, which has it not.
2. **The calling convention of C for floats**, so that a library written in
   Inauguration can be called from Rust, and a Rust library from Inauguration,
   with a float as an argument and as a result. The revision `cdfa540f` gives
   this on the Mac, except that a NaN that is not quiet is made quiet on both
   sides of the call, as [above](#what-a-newer-compiler-gives). Nothing in
   Inuit needs it now: every binding takes and gives the bits of a number as
   integers, so a compiler that has the type `f32` is enough.
3. **Floating point in software for a guest with no vector registers**, for
   `x86_64-unknown-none`, and code that can be loaded anywhere in memory and
   run without a table of addresses to repair. A first step is taken in
   [`inaug/data/float.in`](../../inaug/data/float.in): making a float of a whole number,
   multiplying by ten and dividing by ten are written with whole numbers alone,
   to the last bit. That is what the reader of JSON needs for a number. The
   sum, the difference, the product, the quotient, the larger and the smaller
   of two numbers of 32 bits are written the same way in
   [`inaug/layout/soft.in`](../../inaug/layout/soft.in), and so is the square root of one.
   On them stand the distance and the coverage of the painter in
   [`inaug/layout/paint.in`](../../inaug/layout/paint.in), which run in the code of the guest.
   The compiler at `60f62d6d` computes a number of 64 bits for the guest in
   software, and `inaug/data/number.in`, `inaug/layout/shrink.in` and `inaug/animation/spring.in`
   pass there. A number of 32 bits is still computed with the vector registers,
   which the guest has none of.
4. **Memory the caller lends**: a way to work in a block of memory that the
   caller gives, with no allocator of the language's own, and to say how much
   was needed when it runs out. The editing of a field and the working memory
   show that this works on the Mac when the block is given as a pointer and a
   length and the function returns the room it needed. It has not been tried
   for the guest.
5. **A load and a store of one byte on the targets of Arm**: in `0.9.322`,
   on `aarch64-apple-darwin`, `load8` and `store8` call two functions that do
   not exist. `x86_64-unknown-none` has them as instructions. The revision
   `0ed6b598` has them on `aarch64-apple-darwin` and `60f62d6d` accepts them
   for `aarch64-unknown-none` too. Editing now uses `memcpy` instead of a
   loop of individual stores.
6. **A relocation for every call between two functions**, so that a linker can
   remove the code nothing uses and still link the library. In `0.9.322` the
   calls are fixed distances on every target tried. The revision `0ed6b598`
   writes a relocation for each call on the Mac, and so does the compiler
   installed on this Mac, so a binding names only the functions Rust calls.
   For `x86_64-unknown-none` the calls are still fixed distances, which is no
   matter while nothing removes a function of the payload.
7. **The first argument of a call kept while the second is evaluated**, when
   the second argument is itself a call. In `0.9.322` on the Mac it is lost.
   The revision `0ed6b598` keeps it, and so does the compiler installed on
   this Mac. The named places that stood in for it are removed.
8. **Every function exported in the object for a target of ELF.** For
   `x86_64-unknown-linux-gnu` the compiler at `60f62d6d` writes an object whose
   only symbol defined and global is `main`: none of its functions can be
   called from another language. Inauguration #793 fixed Linux exports.
   For `x86_64-unknown-none`, and for the Mac, the
   same compiler exports every function. The build reads the table of symbols
   of each object it is given, so a compiler that regresses is refused in the
   same way.
9. **A number of 32 bits computed as one.** The type `f32` gives the bit the
   Rust gives, but the compiler at `60f62d6d` keeps every number as 64 bits in
   a register of whole numbers, computes each operation in a larger number and
   rounds it back, and passes every value through the stack between two lines.
   The original distance function took about 350 ns against 1.3 ns in Rust.
   Typed bounds reduced the work, but did not eliminate the conversions.
   Until a number of 32 bits stays in a register of floats between two
   operations, the painter of a desktop draws through the Rust, as [The edge of
   a rounded rectangle in numbers of 32 bits](#the-edge-of-a-rounded-rectangle-in-numbers-of-32-bits)
   says.
10. **A number made from a word that was just loaded.**
    `f32_from_bits(a[2])`, where `a` is a pointer the caller lends, is refused
    with `native-target-not-implemented: target 'aarch64-apple-darwin' with
    linkage 'staticlib' is not implemented by the owned backend`, although
    nothing else is wrong with the file. A name for the word first makes it
    build: `let left = a[2];` and then `f32_from_bits(left)`. The files lend
    the word a name. It is the same for a number of 64 bits with the compiler
    at `60f62d6d`: `f64_from_bits(pair[0])` ends with
    `IEEE bit conversion needs its canonical source type`, as [What Inauguration
    could not do](#what-inauguration-could-not-do) shows.
11. **Numeric conversions.** Use typed locals for conversions between `f32`
    and `Float`, as the [stack shrinker](#the-shrinking-of-the-children-of-a-stack-moved)
    does. The explicit cast spellings above still fail on older compilers.
12. **A shift by 64 places or more refused.** Its count is taken modulo 64 and
    nothing is said. A file must know the range of what it shifts.

## The order in which the parts move

The numbers are the lines of Rust in each crate's `src`, and every line of
Rust in the crate with its tests, at `e21bbca`. The Rust that a part replaces
stays until its gate has passed for both a desktop host and
Space in a guest with no operating system.

| Step | Crate | Lines | What moves first | What must be the same at the end |
| --- | --- | ---: | --- | --- |
| 1 | `inuit` | 2,479 / 3,734 | The commands. The command `in inuit` stops running a child process and calls Inuit through a hosted interface instead. | Exit status, messages, element trees and pictures for fixed fonts, data and pictures. |
| 2 | `inuit-crepus`, `inuit-image` | 594 / 594 and 250 / 278 | What Inuit adds to the lowering of a template, and where it looks for a picture. The parser and the decoders of PNG and JPEG stay libraries. | The View IR, the answer to a malformed input, and the pixels of a picture. |
| 3 | `inuit-core` | 3,342 / 3,342 | Colours and the editing of a field, which are whole numbers; then the arithmetic, the working memory, the reading of JSON and the binding of data. | Offsets in UTF-8, the limit of nesting, the report of memory that ran out, and every step of the square root. |
| 4 | `inuit-soft`, `inuit-anim` | 370 / 704 and 240 / 391 | The springs need portable 64-bit conversions and a guest path. The painter needs 32-bit floats. | The bits of every distance and every coverage over the same points, the pixels of a frame and of a repainted region, and the trace of a spring. |
| 5 | `inuit-scene`, `inuit-layout`, `inuit-text` | 243 / 350, 1,006 / 1,324 and 1,471 / 1,691 | The records, then the rectangles of a layout, then the shaping of text. The reading of a font stays a library. | The records of 64 bytes and their order, every rectangle and clip, when a cache starts over, where lines break, kerning and the bytes of every mask. |
| 6 | `inuit-abi`, `inuit-payload` | 1,380 / 2,742 and 22 / 22 | Last among the crates a guest uses. The seven functions, their offsets and the ownership of memory do not change. | The binary for a target with no operating system, its relocations, its stack, the keycap fixture, the cache and the start of Space's guest. |
| 7 | `inuit-gpu`, `inuit-window`, the live host of `inuit` | 1,058 / 1,310 and 882 / 1,622 | What Inuit decides about events and presentation. Metal, Vulkan and the services of each system stay libraries that Inauguration binds. | Compare GPU and software pictures on real devices with the current tolerance. Check typing, focus and composition. |

The editing of a field, the colours, the working memory, the list that grows in
an arena, the strings and the arithmetic of a number of the JSON reader, the
steps of a binding, the addresses of the items of a list and the hidden text of
a field in step 3 are written in Inauguration, and so is the arithmetic of
rectangles and of rounding, which needs a newer compiler than the one installed
here. In step 6, so are the entry of the guest for the editing and the names of
the keys, which are the first part of `inuit_key`. They pass the check of
numbers on the Mac. With the compiler installed on this Mac, the editing, its
entry, the list that grows in an arena, the strings and the arithmetic of a
number of the JSON reader, the steps of a binding, the addresses of the items of
a list and the hidden text of a field pass it in the code of the guest too. In
step 5, so are the draws that a later solid rectangle hides, which need the
newer compiler too and pass on this Mac alone, because the object it writes for
the guest uses the vector registers. The reader of a decimal, which the class
names of a style in step 3 need before they can move, is written with whole
numbers and passes in both. So are the class names that name a leading, a
border and a radius, which stand on that reader and pass on this Mac. So is
the arithmetic of numbers of 32 bits in software, which the layout needs for a
guest. So are the small helpers of the layout that work on numbers alone, with
the reader of a gap and the gaps of a stack, the placing of a picture in its
box, which divides, and the distance and the coverage of the painter in
software. With the newer compiler all of them pass in both, as
[above](#what-a-newer-compiler-gives), and Inuit draws through these five,
as [Inuit draws through the parts that pass in both
places](#inuit-draws-through-the-parts-that-pass-in-both-places) says. The
Rust of every other part stays until its check has passed in the guest.

## How a step is checked

The Rust that a part replaces is the measure, and it stays untouched until the
part has passed:

- **Numbers.** A function written in Inauguration is called beside the Rust
  one for the same inputs, and every result is compared to the last bit.
  [`crates/inuit-core/tests/inauguration.rs`](../../crates/inuit-core/tests/inauguration.rs)
  is this check for the editing of a field.
- **Pictures.** A screen drawn through the new part is compared pixel by pixel
  with the screen drawn through the Rust.
  [`crates/inuit/tests/drawn_both_ways.rs`](../../crates/inuit/tests/drawn_both_ways.rs)
  does this for every screen under `examples/`, through Inauguration and
  through the Rust.
- **Host and guest.** A desktop host draws the same screen, and Space runs
  the same payload in its guest.

Run `sh examples/bench-languages/run.sh 3 1` for three rounds at 1% of the
shared workloads. The benchmark keeps the Rust layout as a baseline and
compares whole pictures as well as distances, coverages, byte traces and springs.
The nine workloads include full companion repaints after changing a panel
color, moving a label, clipping a panel and restoring the original records.
Linux CI runs `sh examples/bench-languages/run.sh --compile-in` to catch stale
engine imports in all five Inauguration libraries without linking, timing or writing a report.

After all checks pass, Apple Silicon runs write medians, ratios to Rust’s
median and ranges to `docs/benchmarks/languages-median.md`. The
[historical Mac report](../benchmarks/languages.md) keeps its original minima.
On x86-64 Linux with glibc, redirect stdout to save a separate run. Use cached
Cargo dependencies, Rust with LLD, Zig 0.17 and `in` 0.9.323. Set `ZIG` and
`IN` to the compiler paths and `IN_REVISION` to record the compiler revision.
Zig builds position-independent code. The Linux benchmark executable still
needs `-no-pie` because `in` emits absolute addresses for strings in `data.in`.

Without arguments the driver runs 12 rounds at 100%. At a one-minute load
average of 10, or the available CPU count if lower on Linux, it defaults to
three rounds at 1% and refuses larger runs.
