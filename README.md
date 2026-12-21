# Inuit

Inuit is a hardware-accelerated renderer for every platform, driven by `.inui` files.

## What it is

- **One file format.** `.inui` uses the Crepus format. A `.crepus` template
  renders unchanged, and React is an input, as it is in Crepuscularity.
- **A renderer of its own.** Inuit draws the screen itself on every platform:
  Linux, macOS, Windows, iOS, Android and embedded devices. Metal and Vulkan
  do the drawing where they exist, through the lowest layer each system offers.
  The processor alone draws where no graphics processor exists. Today the
  processor draws everywhere, and Metal draws on macOS.
- **Separate from Crepuscularity.** Crepuscularity lowers a template; Inuit
  renders the result.

## Status

The first two milestones are reached. Rover's companion screen is drawn from an
`.inui` file to a picture and an element tree, and a scripted tap prints the
JSON line the iOS companion sends. Pictures are drawn from PNG and JPEG files,
and a C interface and a payload serve a guest with no operating system: Space
ran that payload in such a guest and drew all of its templates with it. A
guest can also have the scene of a screen described for a device of its own,
and can paint any list of records with the processor. The
same screen now shows in a window on macOS, drawn with Metal, and a test
compares that picture with the picture of the processor, pixel by pixel.
[The architecture](docs/design/architecture.md) lists the milestones in order
and says what is built.

## Build and run

The build was made with Rust 1.98.1 and 1.100.1 and, on macOS, Xcode. The edition is 2024.

```sh
cargo build
cargo test

# Rover's companion screen, drawn to a picture and an element tree
cargo run -p inuit-companion -- --snap companion.png --tree companion.json

# The same screen, with one tap on the second row replayed and the result drawn
cargo run -p inuit-companion -- --script examples/companion/tap-items-1.json \
  --after companion-after.png --after-tree companion-after.json

# Any View IR file, with the context that binds it
cargo run -p inuit -- render screen.json --context context.json --snap screen.png

# The companion screen in a window on macOS, drawn with Metal. A click in the
# window prints the line a tap prints. Escape closes the window.
cargo run -p inuit -- window examples/companion/CompanionScreen.inui \\
  --context examples/companion/context.json
```

The core also builds for a target with no operating system:

```sh
cargo build --target x86_64-unknown-none -p inuit-soft
```

## Consumers

- **Rover** uses Inuit for its screens on desktops and phones.
- **Space** uses Inuit inside a freestanding x86_64 guest that has no operating
  system, so the same renderer also has to work without the Rust standard
  library and without a graphics processor. The processor's painter serves
  there as the guest's graphics processor.

## Research

Inuit is built from a study of existing renderers. The studies live under
`docs/research/`, and the design they lead to lives under `docs/design/`.

## Repository

`softwarecorporation/inuit`, a public repository.

Inuit's own code is under the ISC licence, whose text is in [`LICENSE`](LICENSE).
The same code is also used by Inauguration, under that repository's licence,
MPL-2.0. Third-party code is listed in `THIRD_PARTY.md`, and each part of it is
under MIT, Apache-2.0, ISC or BSD.
