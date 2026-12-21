# Inuit — Agent Instructions

## Goal

Inuit is a custom, hardware-accelerated renderer for every platform: Linux, macOS, Windows, iOS, Android and embedded devices. It draws screens that are described in `.inui` files.

## Rules

- `.inui` has the Crepus format. A `.crepus` template must render unchanged, and React is an input. Reuse the Crepuscularity parser where it can be used without pulling in a UI toolkit. Nothing in Inuit may depend on GPUI.
- Inuit renders on its own. It does not wrap a platform UI toolkit or another framework's renderer.
- Hardware acceleration comes first: Metal and Vulkan where they exist, with a software path for devices without a GPU.
- Inuit has two consumers from the start. Rover uses it on desktops and phones. Space consumes Crepuscularity View IR inside a freestanding Inauguration x86_64 guest, which has no operating system. The core, the layout engine, the scene and the software path must build without the Rust standard library, using only `alloc`. The GPU backends and the window layer are optional features.
- The same scene must render on every consumer. A change that breaks one consumer's build is not finished.
- Dependencies need a permissive license: MIT, Apache-2.0, ISC or BSD. Record every dependency and its license in `THIRD_PARTY.md`.
- Use Rust only, with no telemetry and no network access at run time.
- Headless rendering is part of every milestone. An app can render to a PNG, print its element tree and replay scripted input.
- Support every claim with evidence: a file and line, a command and its output, or a link.
- Do not commit, push or publish unless the owner asks for it.
