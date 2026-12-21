# Inuit — Agent Instructions

## Goal

Inuit is a custom, hardware-accelerated renderer for every platform: Linux, macOS, Windows, iOS, Android and embedded devices. It draws screens that are described in `.inui` files.

## Rules

- `.inui` keeps the syntax of templates of Crepus, in its form like HTML and in its indented form: it describes a screen. A `.crepus` template must render unchanged, and React is an input. Inuit's own code is not written in `.inui`: it is written in `.in`, the language of Inauguration. Reuse the Crepuscularity parser where it can be used without pulling in a UI toolkit. Nothing in Inuit may depend on GPUI.
- Inuit renders on its own. It does not wrap a platform UI toolkit or another framework's renderer.
- Hardware acceleration comes first, with the lowest layer each system offers. Metal and Vulkan are called directly where they exist, and on Linux a buffer goes to the screen through the kernel's DRM and KMS calls where no compositor is in the way. The software path is for devices without a GPU and is mandatory.
- Inuit runs on desktops, phones and a freestanding Inauguration x86_64 guest that consumes Crepuscularity View IR without an operating system. The core, the layout engine, the scene and the software path must build without the Rust standard library, using only memory the caller owns: no global allocator, no unwind, and an explicit error when memory runs out.
- Use original, self-contained renderer examples. Keep private consumers, their assets, fixtures, links and integration details out of this public project, including commit messages, benchmarks and previews. Test private integrations in the consumer's checkout.
- The same scene must render on every consumer. A change that breaks one consumer's build is not finished.
- Dependencies need a permissive licence: MIT, Apache-2.0, ISC or BSD. Record every dependency and its licence in `THIRD_PARTY.md`, which `scripts/third_party.py` rewrites from `cargo metadata`.
- Inuit is written in Inauguration: that is the point of `.inui`. It can use a crate or library written in another language only as Inauguration handles it, so that Inauguration owns every binding to that language. Inuit began in Rust, and its code today is Rust. It moves in steps: a part is written again in Inauguration, bound there to the Rust it replaces, and checked against it by the tests and by the pictures before the Rust is removed. Until a part has moved, a change that a consumer needs is still made where the part is.
- No telemetry and no network access at run time.
- Headless rendering is part of every milestone. An app can render to a PNG, print its element tree and replay scripted input.
- Support every claim with evidence: a file and line, a command and its output, or a link.
- Keep the documentation up to date as the work goes: `README.md`, this file and the design under `docs/`. When a part, a rule or a decision changes, change the document that describes it in the same step and include it in the commit that makes the change.
- Commit work in logical steps and push each step to `main` of `softwarecorporation/inuit` when it builds and its tests pass. Use short messages that say what the step adds. Do not rewrite published history, delete branches or discard work without the owner's word.
- A program on a phone reaches Inuit through a plain C interface, in a header beside the crate that draws for that phone. The screen it draws is always `inuit::ScreenFrames`, and what a person does to it is always the `Input` of `inuit-window`, so a screen behaves the same on a desktop and on a phone. A view on a phone keeps no text of its own.
- The crates a program needs on a phone must need no SDK and no package to install, beyond the toolchain that builds them. `docs/design/phones.md` describes the interfaces, and a test or a run must support what it says of them.
- Build with at most 6 parallel jobs, which `.cargo/config.toml` sets. Stop if free disk space falls below 20 GB. Do not use Homebrew. On the machine called `mac`, prefix `cargo` with `SDKROOT=/Applications/Xcode.app/Contents/Developer/Platforms/MacOSX.platform/Developer/SDKs/MacOSX.sdk DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer`, because the shell points at an Xcode that is no longer there.
