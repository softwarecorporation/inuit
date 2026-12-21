# Retaining a guest frame

`inuit_render_cached(request, report, cache)` takes the same first two arguments
as `inuit_render`. Use it for a surface the guest can leave intact between
calls. Use `inuit_render` to composite over an arbitrary background. The cache
belongs at the C boundary: it sees both the input bytes before parsing and the
destination after painting. No layout or scene pointer survives a call.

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
surface. Scratch is independent and disposable. The cache stores the input
documents, font bytes in revision-zero mode, measured runs and glyph masks.
Entries accumulate until reset or font change. On `NO_ROOM`, grow and zero
the cache if `cache.needed` is nonzero, otherwise grow scratch to at least
`report.needed`. Retry; a later allocation can request more space.

A hash covers both documents, dimensions, scale, font and face index. A hit
also requires matching input bytes, target address and stride. A changed frame
reuses text but rebuilds its scene. Mask indices stay stable for one font.
The painter clears the union bounding box of old and new changed records to
zero, then replays all intersecting layers in order. It includes pictures
even when only their pixels changed. A new target, font or geometry, or a
previous record list too large to retain, forces full painting. Row padding
is untouched.

The `inuit-abi` example `frame` takes the output path of `inuit ir
examples/companion/CompanionScreen.inui --for-inuit` as its argument. Run in
release mode from the workspace root on macOS. It uses Arial, discards five
warmups and reports medians of 31 samples. `warm` switches targets to force a
full paint with retained text. `hit` repeats that request on the same target.
Pass `--immutable-font` to test a nonzero revision. Timed mask requests include
lookup and outline work; the other record work excludes those requests.
