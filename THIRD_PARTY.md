# Third-party code

Every crate that Cargo builds with Inuit is listed here with the licence its
manifest declares, as read from `cargo metadata` on 2026-12-27. `scripts/third_party.py`
rewrites this file when a dependency changes. Inuit's own crates (`inuit`, `inuit-abi`, `inuit-android`, `inuit-anim`, `inuit-core`, `inuit-crepus`, `inuit-gpu`, `inuit-host`, `inuit-image`, `inuit-inaug`, `inuit-ios`, `inuit-layout`, `inuit-scene`, `inuit-soft`, `inuit-text`, `inuit-window`)
are under the ISC licence, as `LICENSE` in the root of the repository says.

The project rules allow four licences: MIT, Apache-2.0, ISC and BSD. Every
licence below is permissive, and none asks for Inuit's source to be published.
Where a crate offers a choice, Inuit takes it under MIT or Apache-2.0. A crate
whose licence is none of the four would be listed at the end.

| Crate | Version | Licence as declared | Needed by |
| --- | --- | --- | --- |
| `adler2` | 2.0.1 | 0BSD OR MIT OR Apache-2.0 | through miniz_oxide |
| `android_system_properties` | 0.1.7 | MIT OR Apache-2.0 | through jni |
| `ar_archive_writer` | 0.5.5 | Apache-2.0 WITH LLVM-exception | through psm |
| `arrayvec` | 0.7.9 | MIT OR Apache-2.0 | through naga |
| `ash` | 0.38.0+1.3.281 | MIT OR Apache-2.0 | inuit-gpu |
| `bit-set` | 0.8.0 | Apache-2.0 OR MIT | through naga |
| `bit-vec` | 0.8.0 | Apache-2.0 OR MIT | through bit-set |
| `bitflags` | 2.13.2 | MIT OR Apache-2.0 | through objc2-metal |
| `block-buffer` | 0.12.3 | MIT OR Apache-2.0 | through digest |
| `block2` | 0.6.2 | MIT | inuit-ios |
| `bytemuck` | 1.25.2 | Zlib OR Apache-2.0 OR MIT | through harfrust |
| `bytemuck_derive` | 1.12.1 | Zlib OR Apache-2.0 OR MIT | through bytemuck |
| `caseless` | 0.2.2 | MIT | through crepuscularity-core |
| `cc` | 1.15.0 | MIT OR Apache-2.0 | through miniz_oxide_c_api |
| `cfg-if` | 1.0.5 | MIT OR Apache-2.0 | through jni |
| `cfg_aliases` | 0.2.2 | MIT | through naga |
| `codespan-reporting` | 0.11.1 | Apache-2.0 | through naga |
| `const-oid` | 0.10.3 | Apache-2.0 OR MIT | through digest |
| `core_maths` | 0.1.1 | MIT | through harfrust |
| `cpufeatures` | 0.3.2 | MIT OR Apache-2.0 | through sha2 |
| `crc32fast` | 1.5.6 | MIT OR Apache-2.0 | through miniz_oxide_c_api |
| `crepuscularity-colors` | 0.1.0 | ISC | through crepuscularity-core |
| `crepuscularity-core` | 0.6.1 | ISC | inuit-crepus |
| `crepuscularity-native` | 0.7.0 | ISC | inuit-crepus |
| `crypto-common` | 0.2.2 | MIT OR Apache-2.0 | through digest |
| `digest` | 0.11.3 | MIT OR Apache-2.0 | through sha2 |
| `dispatch2` | 0.3.1 | Zlib OR Apache-2.0 OR MIT | inuit-gpu |
| `equivalent` | 1.0.3 | Apache-2.0 OR MIT | through indexmap |
| `find-msvc-tools` | 0.1.18 | MIT OR Apache-2.0 | through cc |
| `font-types` | 0.12.7 | MIT OR Apache-2.0 | through read-fonts |
| `harfrust` | 0.12.0 | MIT | inuit-text |
| `hashbrown` | 0.17.2 | MIT OR Apache-2.0 | through indexmap |
| `heck` | 0.5.0 | MIT OR Apache-2.0 | through strum_macros |
| `hybrid-array` | 0.4.16 | MIT OR Apache-2.0 | through block-buffer |
| `indexmap` | 2.15.0 | Apache-2.0 OR MIT | through serde_json |
| `itoa` | 1.0.19 | MIT OR Apache-2.0 | through serde_json |
| `jni` | 0.22.5 | MIT OR Apache-2.0 | inuit-android |
| `jni-macros` | 0.22.5 | MIT OR Apache-2.0 | through jni |
| `jni-sys` | 0.4.1 | MIT OR Apache-2.0 | through jni |
| `jni-sys-macros` | 0.4.1 | MIT OR Apache-2.0 | through jni-sys |
| `libc` | 0.2.192 | MIT OR Apache-2.0 | inuit-window |
| `libloading` | 0.8.9 | ISC | through jni |
| `libm` | 0.2.16 | MIT | inuit-core |
| `log` | 0.4.35 | MIT OR Apache-2.0 | through jni |
| `memchr` | 2.8.4 | Unlicense OR MIT | through serde_json |
| `miniz_oxide` | 0.9.1 | MIT OR Zlib OR Apache-2.0 | inuit |
| `miniz_oxide_c_api` | 0.3.1 | MIT | inuit-inaug |
| `naga` | 24.0.0 | MIT OR Apache-2.0 | inuit-gpu |
| `nativelite-xkb` | 0.1.0 | MIT | inuit-window |
| `objc2` | 0.6.5 | MIT | inuit-gpu |
| `objc2-app-kit` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | inuit-window |
| `objc2-cloud-kit` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | through objc2-ui-kit |
| `objc2-core-data` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | through objc2-ui-kit |
| `objc2-core-foundation` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | inuit-ios |
| `objc2-core-graphics` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | through objc2-core-text |
| `objc2-core-image` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | through objc2-ui-kit |
| `objc2-core-text` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | inuit-ios |
| `objc2-core-video` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | through objc2-quartz-core |
| `objc2-encode` | 4.1.0 | MIT | through objc2 |
| `objc2-foundation` | 0.3.2 | MIT | inuit-gpu |
| `objc2-io-surface` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | through objc2-metal |
| `objc2-metal` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | inuit |
| `objc2-quartz-core` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | inuit-ios |
| `objc2-ui-kit` | 0.3.2 | Zlib OR Apache-2.0 OR MIT | inuit-ios |
| `object` | 0.39.1 | Apache-2.0 OR MIT | through ar_archive_writer |
| `once_cell` | 1.21.4 | MIT OR Apache-2.0 | inuit-text |
| `pin-project-lite` | 0.2.19 | Apache-2.0 OR MIT | through tracing |
| `pp-rs` | 0.2.1 | BSD-3-Clause | through naga |
| `proc-macro2` | 1.0.107 | MIT OR Apache-2.0 | through jni-macros |
| `psm` | 0.1.32 | MIT OR Apache-2.0 | through stacker |
| `quote` | 1.0.47 | MIT OR Apache-2.0 | through jni-macros |
| `read-fonts` | 0.41.0 | MIT OR Apache-2.0 | through harfrust |
| `rustc-hash` | 1.1.0 | Apache-2.0/MIT | through naga |
| `rustc_version` | 0.4.1 | MIT OR Apache-2.0 | through jni-macros |
| `rustversion` | 1.0.23 | MIT OR Apache-2.0 | through bytemuck |
| `semver` | 1.0.28 | MIT OR Apache-2.0 | through rustc_version |
| `serde` | 1.0.230 | MIT OR Apache-2.0 | inuit-crepus |
| `serde_core` | 1.0.230 | MIT OR Apache-2.0 | through serde_json |
| `serde_derive` | 1.0.230 | MIT OR Apache-2.0 | through serde |
| `serde_json` | 1.0.157 | MIT OR Apache-2.0 | inuit |
| `serde_spanned` | 1.1.3 | MIT OR Apache-2.0 | through toml |
| `sha2` | 0.11.3 | MIT OR Apache-2.0 | through crepuscularity-core |
| `shlex` | 2.0.1 | MIT OR Apache-2.0 | through cc |
| `simd_cesu8` | 1.2.1 | Apache-2.0 OR MIT | through jni |
| `simdutf8` | 0.1.5 | MIT OR Apache-2.0 | through simd_cesu8 |
| `smallvec` | 1.16.7 | MIT OR Apache-2.0 | through harfrust |
| `spirv` | 0.3.0+sdk-1.3.268.0 | Apache-2.0 | through naga |
| `stacker` | 0.1.25 | MIT OR Apache-2.0 | through crepuscularity-core |
| `strum` | 0.26.3 | MIT | through naga |
| `strum_macros` | 0.26.4 | MIT | through strum |
| `syn` | 3.0.10 | MIT OR Apache-2.0 | through jni-macros |
| `termcolor` | 1.4.1 | Unlicense OR MIT | through naga |
| `thiserror` | 2.0.21 | MIT OR Apache-2.0 | through jni |
| `thiserror-impl` | 2.0.21 | MIT OR Apache-2.0 | through thiserror |
| `tinyvec` | 1.13.3 | Zlib OR Apache-2.0 OR MIT | through unicode-normalization |
| `toml` | 1.2.3+spec-1.1.0 | MIT OR Apache-2.0 | through crepuscularity-core |
| `toml_datetime` | 1.1.3+spec-1.1.0 | MIT OR Apache-2.0 | through toml |
| `toml_parser` | 1.1.7+spec-1.1.0 | MIT OR Apache-2.0 | through toml |
| `toml_writer` | 1.2.0+spec-1.1.0 | MIT OR Apache-2.0 | through toml |
| `tracing` | 0.1.45 | MIT | through crepuscularity-core |
| `tracing-attributes` | 0.1.32 | MIT | through tracing |
| `tracing-core` | 0.1.37 | MIT | through tracing |
| `ttf-parser` | 0.25.1 | MIT OR Apache-2.0 | inuit-text |
| `typenum` | 1.20.1 | MIT OR Apache-2.0 | through hybrid-array |
| `unicode-bidi` | 0.3.18 | MIT OR Apache-2.0 | inuit-text |
| `unicode-ident` | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 | through proc-macro2 |
| `unicode-normalization` | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | inuit-window |
| `unicode-script` | 0.5.9 | MIT OR Apache-2.0 | inuit-text |
| `unicode-segmentation` | 1.14.0 | MIT OR Apache-2.0 | inuit-core |
| `unicode-width` | 0.1.14 | MIT OR Apache-2.0 | through codespan-reporting |
| `unicode-xid` | 0.2.6 | MIT OR Apache-2.0 | through naga |
| `winapi-util` | 0.1.11 | Unlicense OR MIT | through termcolor |
| `windows-link` | 0.100.0 | MIT OR Apache-2.0 | through jni |
| `windows-sys` | 0.61.2 | MIT OR Apache-2.0 | inuit-window |
| `winnow` | 1.0.5 | MIT | through toml |
| `zmij` | 1.0.23 | MIT | through serde_json |
| `zune-core` | 0.5.5 | MIT OR Apache-2.0 OR Zlib | through zune-jpeg |
| `zune-jpeg` | 0.5.17 | MIT OR Apache-2.0 OR Zlib | inuit-image |

## Rune layout motion

The [Rune binding](bindings/rune/src/motion.rs) adapts the default spring
and exponential approximation from `spring.rs` and `math.rs` in
[Anomaly Rune's `rune-motion`](https://github.com/anomalyco/rune/tree/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-motion/src).
Copyright (c) 2026 Anomaly. See the [MIT licence](bindings/rune/RUNE-LICENSE).

## Optional Linux graphics libraries

The [desktop GLES backend](docs/design/linux-display.md#desktop-gles) links
the system's `libEGL.so.1` and `libGLESv2.so.2`. The tested Debian packages
`libegl1` and `libgles2` use [libglvnd](https://gitlab.freedesktop.org/glvnd/libglvnd)
1.7.0 (MIT). The system supplies the vendor driver. Inuit bundles neither
the libraries nor the driver.

## Outside the four named licences

None.
