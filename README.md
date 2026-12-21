# Inuit

Inuit is a hardware-accelerated renderer for every platform, driven by `.inui` files.

## What it is

- **One file format.** `.inui` uses the Crepus format. A `.crepus` template renders unchanged, and React is an input, as it is in Crepuscularity.
- **A renderer of its own.** Inuit draws the screen itself on every platform: Linux, macOS, Windows, iOS, Android and embedded devices. Metal and Vulkan do the drawing where they exist, and every target is hardware accelerated.
- **Separate from Crepuscularity.** Crepuscularity lowers a template; Inuit renders the result.

## Status

Inuit has just started. The first milestone is to draw one `.crepus` screen on macOS, in a window and headlessly.

## Consumers

- **Atlas** uses Inuit for its screens on desktops and phones.
- **Space** uses Inuit inside a freestanding x86_64 guest that has no operating system, so the same renderer also has to work without the Rust standard library and without a GPU.

## Research

Inuit is built from a study of existing renderers: Rune, Masonry, GPUI, Skia, Fabric (React Native's renderer) and Halcyon, among others. The studies live under `docs/research/`, and the design they lead to will live under `docs/design/`.

## Repository

`softwarecorporation/inuit`, a private repository.
