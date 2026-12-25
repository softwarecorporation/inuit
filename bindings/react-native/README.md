# React Native host snapshots

`snapshot` converts one resolved tree of `View` and `Text` hosts to Inuit's
existing React input. Use the string hosts exported here in place of the
platform components. For example, in an app that already uses React JSX:

```jsx
import { snapshot, View, Text } from "./index.js";

const { jsx, context } = snapshot(
  <View nativeID="departure" style={[{ padding: 8 }, { padding: 12 }]}>
    <Text style={{ fontWeight: "600", color: "#183728" }}>Harbour</Text>
  </View>
);
```

Save `jsx` as `screen.jsx` and `JSON.stringify(context)` as `props.json`.
From the repository root, run:

```sh
target/debug/inuit render screen.jsx --context props.json \
  --font examples/fonts/Geist-Regular.ttf --tree tree.json --snap screen.png
```

Pass a new tree for each snapshot. No React installation is needed for the
adapter itself: it reads `type`, `props` and `props.children` only.

Nested style arrays merge left to right, skipping falsy entries. Null or
undefined fields clear earlier values. Both hosts accept integer width,
height, padding and borderRadius, plus #RRGGBB backgroundColor. `View` defaults
to a column and maps `flexDirection: "row"` to Inuit's `hstack`. `Text` adds
color (#RRGGBB), integer fontSize, letterSpacing, fontStyle (normal or italic)
and fontWeight (1–1000, strings "100" through "900" in hundreds, normal or bold).
Put strings and numbers inside `Text`. Inuit validates `nativeID` and
`accessibilityLabel` as `id` and `aria-label`; inline text cannot carry metadata.

This is a static subset. Inuit controls layout and fonts, without Yoga or
device scaling. There is no React reconciler, function component execution,
hooks, key reconciliation, Fabric, native modules, event handling, animation,
image loading, text input or scrolling. Other hosts, registered numeric style
IDs, transforms, percentages and other unsupported styles are rejected.

From the repository root, run `cargo build --locked --bin inuit -j 6` then
`bun test bindings/react-native`. Set `INUIT` to use a different CLI binary.
The test uses a classic JSX factory and compares the CLI's tree and PNG with
an independently written Crepus screen.
