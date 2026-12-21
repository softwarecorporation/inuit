# Fonts for the tests

Real font files under the SIL Open Font License, kept small: a variable font
stands for every weight of its family, two static files of one family stand
for a regular and a bold file, and one static OpenType file stands for the
fonts drawn with CFF outlines. `crates/inuit-text/tests/fonts.rs` reads them,
and a screen can be drawn with them:

```sh
cargo run -p inuit -- render screen.inui --font "examples/fonts/Geist[wght].ttf" \
    --mono "examples/fonts/GeistMono[wght].ttf" --snap screen.png
```

| File | What it is | Source | Revision |
| --- | --- | --- | --- |
| `Geist[wght].ttf` | Geist Sans, variable from 100 to 900, TrueType outlines | https://github.com/vercel/geist-font/blob/d07fbc10040381664adb11ca590ba9402ee1914c/fonts/Geist/variable/Geist%5Bwght%5D.ttf | `d07fbc10040381664adb11ca590ba9402ee1914c` |
| `GeistMono[wght].ttf` | Geist Mono, variable from 100 to 900, TrueType outlines | https://github.com/vercel/geist-font/blob/d07fbc10040381664adb11ca590ba9402ee1914c/fonts/GeistMono/variable/GeistMono%5Bwght%5D.ttf | `d07fbc10040381664adb11ca590ba9402ee1914c` |
| `Geist-Regular.ttf` | Geist Sans at 400, TrueType outlines | `assets/fonts/Geist/Geist-Regular.ttf` in Rover's checkout, which Rover added in its commit `cbd7750`; copied byte for byte | Rover `cbd7750` |
| `Geist-Bold.ttf` | Geist Sans at 700, TrueType outlines, the bold file of the family above | `assets/fonts/Geist/Geist-Bold.ttf` in Rover's checkout; copied byte for byte | Rover `cbd7750` |
| `Geist-Regular.otf` | Geist Sans at 400, CFF outlines | https://github.com/vercel/geist-font/blob/d07fbc10040381664adb11ca590ba9402ee1914c/fonts/Geist/otf/Geist-Regular.otf | `d07fbc10040381664adb11ca590ba9402ee1914c` |
| `InstrumentSans[wdth,wght].ttf` | Instrument Sans, variable in width and from 400 to 700 in weight, TrueType outlines | https://github.com/Instrument/instrument-sans/blob/7fa22308a3d0c94ee2b3cd537a1196b65db34a3e/fonts/variable/InstrumentSans%5Bwdth,wght%5D.ttf | `7fa22308a3d0c94ee2b3cd537a1196b65db34a3e` |

The licence text is kept beside them: `OFL.txt` for Geist and `OFL-InstrumentSans.txt`
for Instrument Sans. Each is the `OFL.txt` at the root of its repository at the
revision above. Rover's `assets/fonts/OFL.txt` is the same file.

The SHA-256 of each file:

```text
73894e0448cae90a92b6c2f8732b7bb9acb7b94c418bff559dad4a18e1de9659  Geist[wght].ttf
87c2aff9723544a9adaea19d92e42a33705c9723624801b6e0224c2206a6af0d  GeistMono[wght].ttf
f911b9088a14bbc90214a8c0c69fed11320f6976fb9445a90029b2196879b2f8  Geist-Bold.ttf
63eed3b8f533234e2ae120fae23e79c92d8dda96bccce4147480c62a2fbddba5  Geist-Regular.otf
bcfc822b25d278866568521de92385dc99b40bd2c3e99db954683d54bf600e70  Geist-Regular.ttf
b24f1812584816958afcf22e22d08e44318c5e51651e25d2438efdde389b33b1  InstrumentSans[wdth,wght].ttf
021caa749f89fecd7c2e40a50499de29e84d2bc19251659b47d499c2fbfffc17  OFL.txt
9e27a72ed30eb49a08678f6a5d6ed98ec7ba5368f541637ee0683ec9134ef966  OFL-InstrumentSans.txt
```

The files were fetched on 2026-12-21 with `curl` from `raw.githubusercontent.com`
at the revisions above, and are unchanged. Each hash above was checked
against its source on 2026-12-21.
