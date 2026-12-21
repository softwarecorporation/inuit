# What Space can keep between frames

**Proposal:** Keep the last successful scene intact while its inputs are unchanged.
When the inputs change, keep only what the caller can afford in a separate byte
slice. Start with glyph masks and one layout. A caller that lends zero bytes for
retention should still get the same picture, warnings and hit targets.

Space runs View IR in a freestanding x86_64 guest. Inuit requires caller-owned
memory, no global allocator, no unwinding and explicit exhaustion errors. It also
requires the same scene on Rover and Space (`AGENTS.md:12–16`). This study reads
the sources at Inuit `90366f8` and the revisions linked below. It does not measure
frame time or establish a minimum guest memory size.

## What survives a call today

`prepare` wraps the supplied memory in a fresh `Scratch`, reads the screen, lays
it out, makes a new mask source and builds the scene (`crates/inuit-abi/src/lib.rs:330–384`).
The bump arena counts alignment gaps in `used`. Resetting to a mark invalidates
everything allocated after it. `Full.needed` describes the failed allocation,
not the final size of the frame (`crates/inuit-core/src/scratch.rs:1–11,45–69`).

| Data | What the code retains | Consequence for reuse |
| --- | --- | --- |
| Layout | Each call starts with an empty measurement slot per node. A slot matches width and height constraints (`crates/inuit-layout/src/lib.rs:128–144,265–275`). | The node index is meaningful within that screen. The final layout also borrows nodes, warnings and positioned glyphs; copying the outer `Layout` alone leaves references into scratch (`crates/inuit-layout/src/lib.rs:49–60,103–116`; `crates/inuit-text/src/lib.rs:130–152`). |
| Glyphs | `ScratchMasks` searches one face's list by glyph and size rounded to a sixteenth of a pixel. It passes the original size to the outline routine. Each nonempty mask gets a page (`crates/inuit-text/src/lib.rs:522–570`). | Two sizes can share a lookup key but supply different outline inputs. A page number names a position in this call's list, not a persistent glyph. |
| Export | Records and page descriptions use offsets from the working buffer. Export copies page bytes from outside that buffer into it (`crates/inuit-abi/src/lib.rs:399–442`). | A caller can replay the export while it leaves the buffer untouched. Reusing the buffer ends that guarantee (`docs/design/architecture.md:118–125`). |

One retry case needs a test before relying on it. When page export runs out of
room, it writes `export.needed` and returns `NO_ROOM`. The outer function then
assigns `report.needed` to that field, even though the report started at zero
(`crates/inuit-abi/src/lib.rs:260–269,402–415,425–433`). This is a source-level
observation, not a reproduced failure.

## Three ways to bound memory

- **Clay 0.14, layout only.** Clay takes an arena from the application, allocates
  its text measurement tables and measured words, then saves the cursor. Beginning
  layout rewinds to that cursor and rebuilds the temporary arrays. The useful
  distinction is between the lifetime of a measurement and that of a frame's
  tree. See [initialization](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4183-L4202),
  [the two regions](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L2220-L2263),
  [frame start](https://github.com/nicbarker/clay/blob/e6cc36941ab2af5d81107617039d6f527a1c660b/clay.h#L4355-L4358)
  and `docs/research/clay.md:1–18` (version, zlib/libpng licence and command output).
- **embedded-graphics 0.8.1, Rust, MIT or Apache-2.0.** Its `no_std` drawing
  path generates pixel positions and colours through iterators without a dynamic
  allocator. It includes primitives, images and monospaced text. Borrow the idea
  for temporary work that can be consumed immediately, not for records a device
  must read later. See the [crate documentation](https://github.com/embedded-graphics/embedded-graphics/blob/embedded-graphics-v0.8.1/src/lib.rs#L1-L24)
  and [manifest](https://github.com/embedded-graphics/embedded-graphics/blob/embedded-graphics-v0.8.1/Cargo.toml#L1-L11).
- **U8g2 2.35.30, C, static buffer configuration.** For the same 16-by-4 tile
  display, its [generated buffers](https://github.com/olikraus/u8g2/blob/2.35.30/csrc/u8g2_d_memory.c#L6-L38)
  offer 128, 256 or 512 bytes for one, two or four tile rows. `NextPage` sends
  the current rows before reusing their storage. This bounds the drawing buffer,
  not the entire application. Static storage avoids a heap but does not give each
  caller ownership. See the [page loop](https://github.com/olikraus/u8g2/blob/2.35.30/csrc/u8g2_buffer.c#L107-L133)
  and [two-clause BSD terms for that code](https://github.com/olikraus/u8g2/blob/2.35.30/csrc/u8g2_buffer.c#L7-L28).

These are source comparisons, not proposed dependencies or claims about every
driver, font or build configuration.

## Proposed minimum rules

1. **Give the caller two lifetimes.** Leave the existing one-shot calls alone.
   For optional reuse, accept disjoint frame and retained slices per instance.
   Give one writer exclusive use. Do not reuse a frame until its last reader
   finishes; wait or supply another frame buffer. An unchanged frame can reuse
   its export without invoking `prepare` at all. Keep the corresponding hit-test
   layout for input, not just its pixels.
2. **Keep one complete layout.** Start with an exact match on View IR, bindings,
   viewport, scale, font contents and face index (request inputs in
   `crates/inuit-abi/src/lib.rs:66–83,333–342`). Compare bytes or require caller
   revisions that change on every edit, including in-place edits. Clear on revision
   wrap or renderer change. A hash can reject a mismatch; it cannot certify equality.
   Save rectangles, clips, text origins, text metrics, ranges into copied `Placed`
   records and warnings in node order. Reconstruct slices only for the current
   borrow. On any mismatch, recompute the whole layout, including hit targets.
3. **Keep ink independently.** Use a bounded table and byte area for masks. Look
   up the current frame first, as today. On a miss, match the font revision, face
   index, glyph and exact raster size bits in the retained table. Include weight,
   variation coordinates or subpixel phase when they affect rasterization. Save
   dimensions, bearings and coverage bytes, not `GlyphMask.page`
   (`crates/inuit-text/src/lib.rs:339–361`). Copy a hit into frame storage and
   assign its page in first-use order. For example, changing `AB` to `BA` should
   miss layout but let `B` reuse its ink as the new first page.
4. **Bound replacement and failure.** Partition retained bytes up front between
   the layout and masks, including keys and metadata. Use checked lengths, alignment
   and relative offsets. Clear the mask table and rewind its byte area together
   when full; skip an entry larger than the entire area. Invalidate before overwrite
   and publish only complete entries. A cache that cannot fit an entry stays cold.
   Required frame data that cannot fit must still return `Full` or `NO_ROOM` with
   `needed`; never publish a partial frame. Do not depend on a warm cache to size
   scratch.

## Inuit takeaways and milestones

The milestone numbers follow `docs/design/architecture.md:193–205`. These are
proposed checks, not completed work.

- **5 — Serve Space.** Replay `examples/scene/README.md:17–35` from an untouched
  export. Exhaust scratch during page description export, check `needed` and retry.
  Keep the one-buffer offset contract. Avoid global storage.
- **6 — Complete text.** Change the font in place, then vary size within one
  rounding bucket. Compare cold and warm glyph positions, masks and pixels.
- **7 — Keep a steady frame.** Reuse the whole frame first. Then replay edits,
  resize and scripted taps with retention disabled, warm and forced to evict.
  Require identical records, pixels, warnings and hits. Report scratch bytes,
  retained bytes and avoided layout and raster calls separately.
