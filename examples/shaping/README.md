# OpenType shaping cases

`cases.tsv` has no header. Each row contains a font path, zero-based face index,
one UTF-8 word and the HarfBuzz JSON glyph array, separated by tabs. Clusters
(`cl`) are UTF-8 byte offsets. Glyph IDs and positions depend on the font version.

The rows cover Arabic joining with two fatha marks, pointed Hebrew, the Devanagari
क्त conjunct with a pre-base vowel, Thai marks above and below the base, and
the `To` kern pair and `ff` ligature in bundled Geist.

From the repository root on macOS, reproduce the rows with HarfBuzz 14.2.1
and compare them to the fixture (no diff means a match):

```sh
while IFS="$(printf '\t')" read -r font face word expected; do
  printf '%s\t%s\t%s\t' "$font" "$face" "$word"
  hb-shape --shapers=ot --utf8-clusters --no-glyph-names -O json \
    --face-index="$face" "$font" "$word"
done < examples/shaping/cases.tsv | diff -u examples/shaping/cases.tsv -
```

`cargo test -p inuit-text --features shaping --test shaping` checks the
clusters, IDs, offsets, horizontal advances and final glyph origins. Tests
skip missing Mac fonts. To render the same cases together on macOS:

```sh
inuit render examples/shaping/Scripts.inui --font examples/fonts/Geist-Regular.ttf \
  --fallback /System/Library/Fonts/SFArabic.ttf \
  --fallback /System/Library/Fonts/SFHebrew.ttf \
  --fallback /System/Library/Fonts/Kohinoor.ttc \
  --fallback /System/Library/Fonts/ThonburiUI.ttc \
  --width 600 --height 640 --scale 1 --snap shaping-scripts.png
```
