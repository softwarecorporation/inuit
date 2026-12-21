# Benchmarks of languages on Inuit's work

Inuit is to be written in Inauguration. To know what that costs, the same
small pieces of Inuit's painter were written in more than one language and
measured on the same work. The program is `examples/bench-languages/run.sh`.

## The work

- **Ten million points.** The distance of each point from a rounded rectangle
  and the coverage of its pixel, as [`inuit-soft`](../../crates/inuit-soft/src/lib.rs)
  computes them: rectangles at fractional places, a different radius for each
  corner, from none to wider than the rectangle, and points inside, outside
  and on the edge.
- **Six rectangles.** The six rectangles of Rover's companion screen, in the
  order the screen draws them, filled into a picture of 780 by 1688 pixels, a
  hundred times over.

## The result of 2026-12-21

Measured on the Mac that also builds other projects, with a load average of
about 60. Twelve rounds ran in turn: one of Rust, then one of Zig. The table
gives the shortest time, which is the steadiest figure on a loaded machine.

| Work | Rust, release | Zig 0.17, `ReleaseFast` | Zig against Rust |
| --- | ---: | ---: | ---: |
| Ten million points | 348.4 ms | 301.7 ms | 0.87 |
| Six rectangles, a hundred times | 34.1 ms | 34.4 ms | 1.01 |

Both languages gave the same answer for every point and the same pixel for
every pixel: no distance differs in its bits, no coverage differs, and no
pixel of the two pictures differs.

| Compiler | Version |
| --- | --- |
| Rust | 1.98.1, with `target-cpu=native`, fat LTO and one unit of code generation |
| Zig | 0.17.0, with `-O ReleaseFast -fllvm -mcpu=native` |

## What the numbers show and do not show

- **On this work, Rust and Zig are close.** Zig took 13 percent less on the
  points and the same time on the rectangles. The medians over the twelve
  rounds were further apart and in both directions, because of the load.
- **Inauguration could not take part.** It has no 32-bit float arithmetic that
  a machine performs, and its built-in `Float` is a 64-bit float passed in
  integer registers. [Inuit in Inauguration](../design/inauguration.md) says
  what it needs before it can.
- **Two functions are not a renderer.** They say how two languages compute a
  distance and fill a rectangle. They say nothing about a layout engine, the
  shaping of text, or a graphics processor.

## Run it again

```sh
sh examples/bench-languages/run.sh
```

It builds the Zig object and the Rust program in turn, through the build slot
of the repository, and prints the counts that differ and one line for each
round. The six rectangles are kept in `records.rs`. `extract.rs` writes that
file again from the companion screen.
