# Slug: a renderer study

Slug is a commercial library by Eric Lengyel of Terathon Software that draws text and vector
graphics on a graphics processor straight from the quadratic Bézier curves of a font, with no glyph
atlas and no distance field (https://sluglibrary.com/, "Glyph Rendering", read 2026-12-21). Its
algorithm was published in the Journal of Computer Graphics Techniques in 2017, and in March 2026 its
author put the patent in the public domain and published reference shaders under a permissive
license (https://terathon.com/blog/decade-slug.html, read 2026-12-21). This study reads the paper,
the shaders, the manual and the product pages.

## Facts

| Item | Value | Source |
| --- | --- | --- |
| Product | Slug Library by Terathon Software LLC. The manual is "Version 7.6", copyright 2017-2026. A Windows demo was updated 9 September 2026 | `https://sluglibrary.com/SlugManual.pdf` title page; `https://sluglibrary.com/`, read 2026-12-21 |
| Old pages | `https://terathon.com/slug/` returns 404. `https://terathon.com/blog/?p=17` serves the blog index, not a post | `curl`, read 2026-12-21 |
| Open source | `https://github.com/EricLengyel/Slug`, revision `e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d`, committed 2026-12-07. Two reference shaders, 281 and 101 lines, a README and license files | Clone under `/tmp`, `git log -1 --format=%cI` |
| License of the shaders | Dual license: MIT or Apache License 2.0, at the user's choice. `SlugPixelShader.hlsl` line 3 says MIT. The README adds: "If you do use this code in software that gets distributed in any way, then you are required to give credit." | [`LICENSE` L1-L6](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/LICENSE#L1-L6), [`README.md` L12](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/README.md#L12) |
| Patent | United States patent 10,373,352, granted 2019. Its term was disclaimed, and the algorithm was dedicated to the public domain on 2026-03-17 | https://terathon.com/blog/decade-slug.html, "Patent Announcement", read 2026-12-21 |
| Paper | Eric Lengyel, "GPU-Centered Font Rendering Directly from Glyph Outlines", Journal of Computer Graphics Techniques, volume 6, number 2, pages 31-47, published 2017-06-14. Licensed CC BY-ND 3.0. It ships a GLSL pixel shader | https://jcgt.org/published/0006/02/02/, read 2026-12-21 |
| Product license | Proprietary. Sold per title or as a perpetual license, prices by negotiation. A single-engineer license costs $1500 once. Full source is included | https://sluglibrary.com/, "Licensing" and "The Product", read 2026-12-21 |
| Language required | C++ library with a C++ interface. Shaders in HLSL, GLSL, Metal and PSSL. No Rust | Manual, "Slug Library Overview", page 9; https://sluglibrary.com/slug.pdf, read 2026-12-21 |
| Graphics processor required | Direct3D 10 or later, OpenGL 3.3, OpenGL ES 3.0, Vulkan, Metal or WebGL2. Shader model 4.0 or later | Manual, section 4.1, page 33 |

## Lessons for Inuit

The idea is free to use now: for each pixel, count the crossings of a horizontal and a vertical ray
with a glyph's curves, using a three-bit classification of each curve that cannot miscount, and turn
the distances into a coverage value. Inuit could write that as a glyph shader for Metal and Vulkan
for large or transformed text, and the reference shaders are a permissive starting point. It needs a
graphics processor with loops of varying length in the fragment shader and with 16-bit floating-point
and integer textures, so it cannot run in Space. There, Inuit needs a CPU rasterizer of the same
outlines, and the paper's own figures suggest why the curve method is a poor choice for small text on a
weak chip. The library itself shows how to keep a text engine free of an operating system: it makes
no external calls and allocates no memory, and the application supplies every buffer. Inuit accepts
only permissively licensed Rust, which rules the product out.

## Drawing

Each glyph is drawn as one quad that covers its bounding box, or as a polygon of three to six
vertices for large sizes (https://sluglibrary.com/, "Glyph Rendering"; manual, section 4.13, page 46).
The fragment shader finds how much of the pixel the glyph covers. It reads the glyph's curves from
two textures and never samples a picture. The paper describes the method in sections 2 to 4
(https://jcgt.org/published/0006/02/02/paper.pdf, read 2026-12-21).

The curve test is the core. A quadratic Bézier curve has three control points. The shader moves the
curve so that the pixel is at the origin, then takes the sign of each point's y coordinate. The
three signs pick one of eight classes, and a 16-bit table, `0x2E74`, says whether each of the two
roots may change the winding number (paper, Table 1 on page 37 and Equation 2 on page 38). The
reference shader computes it with three sign bits and a shift
([`SlugPixelShader.hlsl` L17-L32](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L17-L32)).
The roots are then solved with the quadratic formula, with the discriminant clamped to zero, and a
nearly linear curve is solved as a line
([L34-L62](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L34-L62)).
The author writes that earlier methods lost pixels or drew stray ones when a ray passed near a point
where two curves meet, and that the classification removes that fault for all finite inputs (paper,
section 2, pages 35-36).

Coverage comes from the distance of each crossing from the pixel center. A root at x adds
`saturate(x + 0.5)` and a second root subtracts it, so the sum is antialiased along the ray
([`SlugPixelShader.hlsl` L195-L215](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L195-L215);
paper, Equation 3, page 38). The same is done for a vertical ray, and the two coverages are combined
with weights ([L96-L137](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L96-L137)).
The result multiplies the vertex colour ([L277-L281](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L277-L281)).

A pixel does not test every curve of its glyph. Each glyph is cut into horizontal and vertical bands,
and a band texture lists the curves that cross each band, sorted by their largest coordinate. The
shader loads the two bands that contain the pixel and loops over their curves. It leaves the loop as
soon as a curve lies more than half a pixel behind the pixel
([`SlugPixelShader.hlsl` L152-L193](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L152-L193)).
The paper limits a glyph to 16 bands in each direction (paper, section 3, page 39). The conversion
tool now takes up to 32 (manual, "Font Conversion", page 260).

The quad must be a little larger than the glyph, or the pixels that the outline only partly covers
are never drawn. The reference vertex shader widens it by exactly half a pixel in each direction,
computed from the model-view-projection matrix and the viewport size each time a glyph is drawn.
The author calls this dynamic dilation and dates it after the paper
([`SlugVertexShader.hlsl` L47-L63](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugVertexShader.hlsl#L47-L63);
blog, "Dynamic Dilation"). The blog also records that the band-split optimization and the
supersampling of the paper were later removed.

What the method needs from a graphics processor: two texture reads with no sampler, one of
16-bit floating-point control points and one of 16-bit unsigned integers, integer bit operations,
a square root, screen-space derivatives, and a loop whose length is read from a texture
([`SlugPixelShader.hlsl` L8-L14](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L8-L14),
[L146-L147](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L146-L147),
[L166-L175](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L166-L175)).
The library binds the curve texture to slot 0 and the band texture to slot 1, and passes the matrix
and the viewport to the vertex shader (manual, section 4.1, page 33). A program calls the graphics
API itself. Every one of those APIs needs a driver and an operating system, and WebGL2 needs a
browser. The library calls nothing.

## Text and layout

The application gives Slug a string in UTF-8. `CompileString` turns it into a list of glyphs and
stores them in a `CompiledStorage` object. Layout functions then place the glyphs, and `CountSlug`
and `BuildSlug` write the vertices and triangles into buffers that the application has allocated on
the graphics processor (manual, section 4.2, pages 36-37). Layout can apply kerning, ligatures,
mark attachment, glyph composition, alternate substitution and bidirectional order (manual, chapter
2, and https://sluglibrary.com/, "Text Layout"). I did not read how each of these is computed.

A vertex carries its position and a normal for dilation, its position in em units, the place of its
glyph's data in the band texture, a 2 by 2 inverse Jacobian matrix, a band transform and a colour.
It is 68 or 80 bytes in five attributes (manual, "Vertex structure", pages 247-248). The number of
vertices does not depend on the number of curves in a glyph.

Font data comes from a standalone tool, `slugfont`. It reads `.ttf`, `.otf`, `.ttc` and `.otc`
files and writes a `.slug` file holding the outlines, band data, kerning data, mark attachment data
and colour layers (https://sluglibrary.com/, "The Product"; manual, page 9). A cubic outline is
replaced by quadratic curves, and a straight line is stored as a quadratic curve with a repeated end
point (manual, "Font Conversion", page 261; [`README.md` L21](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/README.md#L21)).
The paper lists Arial at 3,223 glyphs: 894 KB as a TTF file and 1,549 KB after conversion (paper,
Table 3, page 45).

Effects are drawn as extra geometry. A hard drop shadow and a geometric outline are written before
each glyph's own geometry, so that they render behind it, and the outline needs widened contours
generated when the font is converted (manual, section 4.11, page 45). An optical-weight option takes
the square root of the
coverage to darken small text ([`SlugPixelShader.hlsl` L128-L134](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/SlugPixelShader.hlsl#L128-L134)).
A softer glow comes from treating the pixel as larger (paper, section 6, page 45). The method ignores
font hinting; the README suggests choosing a font size whose cap height is a whole number of pixels
([`README.md` L20](https://github.com/EricLengyel/Slug/blob/e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d/README.md#L20)).

## Element tree

Slug has no element tree. It lays out lines of text and draws icons and pictures. Placement in an
interface is left to the application.

## Input

Slug takes no input.

## Headless rendering

I found no headless mode. Rendering needs a graphics context, and the manual's examples hand the
shader strings and textures to Direct3D or OpenGL (manual, section 4.1). The website offers a
Windows demo program (https://sluglibrary.com/, "Demo").

## Phones, embedded devices and no_std

The library makes no external function calls and allocates no memory (https://sluglibrary.com/slug.pdf,
"Compatibility", read 2026-12-21). The application allocates the compiled storage, the vertex
buffers and the two textures, and supplies one storage object per thread (manual, pages 100-101).
The product page lists Windows, macOS, Linux, iOS, Android and game consoles
(https://sluglibrary.com/, "The Product"). So the library itself needs no operating system, but it
cannot draw without a graphics driver, which does. In a guest with no graphics processor, the
per-pixel winding number could be computed on the processor, but the paper's figures show the cost
of evaluating curves at every pixel. The author measured 1.1 milliseconds for fifty lines of Arial at
32 pixels per em filling two megapixels on a GeForce GTX 1060, and 13.3 milliseconds for a
decorative font with 546 curves per capital letter, against 26 microseconds for a shader that samples
a stored glyph image (paper, Table 2, pages 43-44). Inuit's CPU path should rasterize outlines
once per glyph and size, and reuse the result, which this method was designed to avoid.

## What Inuit should borrow

1. The root eligibility table and the coverage formula, now public, for a shader that draws large
   or transformed glyphs without an atlas.
2. The data layout: control points stored so that neighbouring curves share a texel, bands that
   list only the curves a pixel can meet, and one quad per glyph.
3. Widening the quad by half a pixel in the vertex shader, so that no edge pixel is lost.
4. Credit to the author, as the README asks, and the MIT or Apache license text.
5. A text engine that allocates nothing and receives every buffer from its caller.

## What Inuit should avoid

1. The commercial library: its license is neither permissive nor free, and it is C++.
2. Curve evaluation for small text on a slow graphics processor or on a processor without one. An
   atlas remains the right choice there.
3. Depending on hinting or on a pixel grid, which this method does not provide.
4. A fragment loop over all the curves of a glyph; the bands are what make the method practical.

## Not verified

- I did not see the source of the commercial library; it is not public.
- I did not compile or run the reference shaders, and I measured nothing. The figures are the
  author's, from 2017 hardware.
- I read the paper, the manual and the fact sheet as extracted text, without their figures.
- I did not read the original blog post at `?p=17`; its text is no longer served at that address.
- How Slug computes kerning, ligatures and bidirectional layout is described only in overview form
  in what I read.

## Sources

All read on 2026-12-21.

- `https://github.com/EricLengyel/Slug` at `e8c5f6dfdf04c7d855cd4a6d00325a96e72e701d`: `README.md`,
  `LICENSE`, `LICENSE-MIT`, `LICENSE-APACHE`, `NOTICE`, `SlugPixelShader.hlsl`,
  `SlugVertexShader.hlsl`.
- `https://jcgt.org/published/0006/02/02/`: the article page, `paper-lowres.pdf`, `bibtex.bib`.
- `https://terathon.com/blog/decade-slug.html`, "A Decade of Slug", 2026-03-17.
- `https://sluglibrary.com/`: the product page, `SlugManual.pdf`, `slug.pdf`, `slug_algorithm.pdf`.
- `https://terathon.com/slug/` and `https://terathon.com/blog/?p=17`, to confirm what they serve.
