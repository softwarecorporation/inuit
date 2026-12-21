# UI SDK from Vercel Labs: a renderer study

`vercel-labs/ui` is the UI SDK, a TypeScript library of interface behaviors
from Vercel Labs. It supplies keyboard navigation, focus, selection, dismissal,
popups, drag and drop and the ARIA attributes they need, as small functions in
`@ui-sdk/core`, with adapters for React, Vue, Svelte, Solid, web components and
Angular ([`README.md` L3-L5](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/README.md#L3-L5)).
Its own guide says what it is not: "It isn't a component library. It's the layer
underneath one" ([`AGENTS.md` L3](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/AGENTS.md#L3)).
It has no renderer. It does not draw pixels, lay out text or open a window. The
author writes the markup and the styles, a browser renders them, and UI SDK
attaches behavior and accessibility attributes to the resulting DOM elements
([`AGENTS.md` L9](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/AGENTS.md#L9)).
React is one of six frameworks it can attach to, not an input to a compiler.

## Facts

| Item | Value | Source |
| --- | --- | --- |
| Repository | `https://github.com/vercel-labs/ui`, default branch `main`, description "A library of behaviors for agents to build and drive the next generation of user interfaces." | GitHub API, read 2026-12-21 |
| Revision read | `c6507be6c850ecf69147101ec01d8b8aeff181c6`, committed 2026-12-18 01:46:28 UTC | `git log -1` in the clone |
| License | Apache License 2.0. `LICENSE` begins "Apache License Version 2.0, January 2004"; `@ui-sdk/core` has `"license": "Apache-2.0"` | [`LICENSE` L2-L4](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/LICENSE#L2-L4), [`packages/core/package.json` L21](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/package.json#L21) |
| Latest version | `@ui-sdk/core` 0.1.0-beta.26, and the same version for the other packages, released on GitHub on 2026-12-18 | [`packages/core/package.json` L3](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/package.json#L3), GitHub releases API |
| Rust version required | None. The project is TypeScript only and has no Rust | File types in the clone |
| Runtime dependencies | None in `@ui-sdk/core`. Its manifest lists only `devDependencies` (jsdom, typescript, vitest) | [`packages/core/package.json`](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/package.json), [`AGENTS.md` L30](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/AGENTS.md#L30) |
| Size | `packages/core` has 847 TypeScript files with 207,491 lines, unit tests included. The six adapters have between 23,613 and 32,873 lines each. The repository holds 10,524 files. The clone is 32 MB | Measured in the clone with `find` and `wc` |
| Age | Repository created 2026-10-26. The earliest commits the API lists on `main` are dated 2026-10-28. The core changelog has 26 version headings | GitHub API; [`packages/core/CHANGELOG.md`](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/CHANGELOG.md) |
| Activity | Last commit on `main` 2026-12-18. The API reports a push on 2026-12-20, 9,185 stars, 352 forks, 254 open issues and 7 contributors (4 people: shadcn 1195 commits, benjamincanac 109, shuding 40, ctate 1; 3 bots) | GitHub API, read 2026-12-21 |
| Maturity | Beta. "UI SDK is currently in beta. The framework, APIs, documentation, and behavior may change before general availability." | [`README.md` L16](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/README.md#L16) |

## Drawing

This section does not apply. UI SDK has no drawing code. A search of `packages/`
for `getContext(`, `<canvas`, `webgl` and `OffscreenCanvas` finds one drawing
call: the color picker paints its spectrum into a 2D canvas
([`color-picker-parts.ts` L114](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/components/color-picker/color-picker-parts.ts#L114)).
The file named `renderer.ts` in core is glue for the framework adapters, and its
first comment says it is "For framework renderers only"
([`renderer.ts` L1-L8](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/renderer.ts#L1-L8)).

What reaches the screen is HTML, CSS and DOM events. State appears as data
attributes and CSS variables
([`AGENTS.md` L9](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/AGENTS.md#L9)).
An open part carries `data-open` and a closed one `data-closed`; a checked part
carries `data-checked`, `data-unchecked` or `data-indeterminate`
([`attrs.ts` L8-L26](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/foundation/kernel/attrs.ts#L8-L26)).
The guide forbids a combined `data-state` attribute
([`architecture.md` L110](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L110)).
A small stylesheet declares a CSS layer named `ui-sdk` so that any author style
wins over it ([`layer.css` L1-L6](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/layer.css#L1-L6)).

## Text and layout

This section does not apply for text. UI SDK never measures, shapes or lays out
text. The browser does that, and the author's stylesheet decides the fonts.

The library does place popups. A positioning function takes an anchor and an
element, flips to the side with more room, shifts along the anchor, swaps
logical sides in right-to-left text, and writes `data-side`, `data-align`,
`--available-height`, `--available-width`, `--anchor-width`,
`--anchor-height` and `--transform-origin`. It places once on bind, then checks
on each animation frame while something moves and sleeps after a few still
frames ([`architecture.md` L166](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L166)).
Right-to-left support is a function, `isRTL`, exported from core
([`index.ts` L41](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/index.ts#L41)).

## Element tree

UI SDK keeps no tree of its own. Its layers, from the bottom up, are a kernel,
platform helpers, one folder per "job" (focus, selection, drag and drop,
popups, lists, motion, forms and others), one folder per component, and page
services such as overlays, history and the agent bridge
([`architecture.md` L5-L15](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L5-L15)).

The unit is a primitive. `definePrimitive` takes a component's options, its
state, an api that changes the state, and its parts, called slots, with no
markup ([`primitive.ts` L57-L62](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/foundation/kernel/primitive.ts#L57-L62)).
Each slot declares the HTML attributes it renders, the events it handles and
when it is present. An adapter then renders each slot as a real element. The
React adapter's `createParts` returns one component per slot
([`use-primitive.tsx` L1518](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/react/src/use-primitive.tsx#L1518)),
and every adapter offers the same `createParts` with the same names
([`architecture.md` L120-L128](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L120-L128)).
A part re-renders for a state key only if its render function read that key
([`architecture.md` L128](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L128)).
Attributes are plain strings, so the same attributes can be written into HTML
on a server before any script runs ([`architecture.md` L100](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L100)).

The repository ships 52 component folders under `packages/core/src/components/`,
from `accordion` to `waterfall`
([`packages/core/src/components`](https://github.com/vercel-labs/ui/tree/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/components)).
Every one of them ships in all six frameworks
([`contributing/README.md` L29](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/README.md#L29)).

## Input

Input is the substance of this library. A behavior is one thing an interface
does, such as moving focus with the arrow keys
([`AGENTS.md` L7](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/AGENTS.md#L7)).
One roving-focus engine keeps a single tab stop for a group of parts and moves
it with the arrow keys, Home and End; Tabs, Radio Group, Toggle Group, Toolbar,
Menubar and Carousel all run on it
([`roving-focus.ts` L1-L4](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/foundation/focus/roving-focus.ts#L1-L4),
[`architecture.md` L21](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L21)).
Other shared engines cover typeahead, list selection, pointer tracking for
drag and drop, and popups
([`architecture.md` L19-L27](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L19-L27)).

A slot declares its DOM events, and the adapters forward the browser's events
to them. The author's own handlers run first and may call `preventDefault()`
([`architecture.md` L103](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L103)).

Every overlay uses one popup layer. It owns presence and the return of focus,
the browser's top layer (`popover="manual"`), positioning, dismissal by an
outside press or Escape, and the three parts of a modal popup: consuming the
outside press, trapping focus, and making the rest of the page inert
([`architecture.md` L142-L162](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L142-L162)).

## Headless rendering

UI SDK renders nothing, so it has no headless renderer. It has tests and an
agent bridge that serve the same purpose for a web page.

- `@ui-sdk/core/testing` mounts a primitive from markup without a framework,
  presses keys, types, clicks and drags, and reads what changed
  ([`testing.ts` L1-L5](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/testing.ts#L1-L5)).
- `checkPattern` checks a mounted widget against one of 15 WAI-ARIA Authoring
  Practices patterns: roles, states and references first, then the pattern's
  keys pressed from the focused element
  ([`check-pattern.ts` L1-L5](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/testing/check-pattern.ts#L1-L5),
  [L28-L43](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/testing/check-pattern.ts#L28-L43)).
- The browser tests run each component in every framework in Chromium, and
  the web-component build also in WebKit and Firefox
  ([`tests/README.md` L51-L56](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/tests/README.md#L51-L56)).
  There are separate specs for accessibility, screen readers, right to left and
  server rendering
  ([`tests/README.md` L29-L33](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/tests/README.md#L29-L33)).
- Each package entry has a gzip size budget, measured after minification with
  gzip level 9. The budget for `@ui-sdk/react/button` is 10,110 bytes
  ([`size-budget.json` L9](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/size-budget.json#L9),
  [`size.mjs` L421](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/scripts/size.mjs#L421)).
- The agent bridge reads every live component on a page and drives it through
  its own api, "without a screenshot, a page snapshot or a click". A `snapshot`
  tool lists each component with a reference, its kind, its label, its value or
  state and its actions
  ([`agent.ts` L1-L6](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/packages/core/src/page/agent/agent.ts#L1-L6)).

## Phones, embedded devices and no_std

This section does not apply. UI SDK needs a browser document object model and
CSS, so it runs wherever a browser engine runs and nowhere else. Nothing in
`packages/` mentions React Native. No part of it can build without an
operating system, and it has no code that Inuit's `alloc`-only core could use.

## What Inuit should borrow

- The agent bridge as a model for headless control. An agent reads a list of
  components with a stable reference, a role, a name, a state and the actions it
  may perform, and then acts through that list. Inuit's element tree and
  scripted input could expose the same shape.
- A checker that tests a tree against a named accessibility pattern. Native SDK
  and UI SDK both treat an unnamed control as an error rather than a review
  note.
- A reason on every state change. A change carries a `reason`, the `event`
  that caused it and its `source`, and a handler may cancel it
  ([`architecture.md` L52](https://github.com/vercel-labs/ui/blob/c6507be6c850ecf69147101ec01d8b8aeff181c6/contributing/architecture.md#L52)).
  Inuit's event strings could carry the same three facts.
- Attributes that are plain strings and safe to write before anything is
  interactive. A tree described this way can be serialized and checked before
  a window or a GPU exists.
- A gzip budget per entry, checked in CI. It keeps a small library small.
- One contract across many consumers. Six frameworks consume the same
  primitives with the same names, which is the discipline Inuit needs between
  Rover and Space.

## What Inuit should avoid

- Any dependence on the DOM, CSS or the browser's top layer. None of it exists
  in Inuit's guest.
- The cost of six adapters. The adapters hold 167,954 lines of TypeScript
  beside 207,491 lines in core. Inuit has two consumers and should not grow a
  matrix of front ends.
- A core of 207,491 lines for behavior alone. Inuit's layout, scene and
  software rasterizer have to stay far smaller to build inside a guest.

## Not verified

- I did not install the packages, run the tests or open an example in a
  browser. Every statement comes from the source and the guides in the
  repository.
- I read the landing page of https://ui-sdk.dev/docs and no other page of the
  documentation site.
- The line counts include each package's own unit tests, which I did not
  subtract.
- The GitHub API lists 7 contributors, of which 3 are automation accounts. The
  API counts commit authors on the default branch only.
- npm download counts were not read.

## Sources

Repository `vercel-labs/ui` at `c6507be6c850ecf69147101ec01d8b8aeff181c6`, read 2026-12-21:

- `README.md`, `AGENTS.md`, `LICENSE`, `package.json`, `size-budget.json`.
- `contributing/README.md`, `contributing/architecture.md`.
- `tests/README.md`.
- `packages/core/package.json`, `packages/core/CHANGELOG.md`,
  `packages/core/src/index.ts`, `packages/core/src/renderer.ts`,
  `packages/core/src/testing.ts`, `packages/core/src/layer.css`.
- `packages/core/src/foundation/kernel/primitive.ts`,
  `packages/core/src/foundation/kernel/attrs.ts`,
  `packages/core/src/foundation/focus/roving-focus.ts`,
  `packages/core/src/foundation/canvas/connect.ts`.
- `packages/core/src/testing/check-pattern.ts`,
  `packages/core/src/page/agent/agent.ts`,
  `packages/core/src/components/color-picker/color-picker-parts.ts`.
- `packages/react/src/use-primitive.tsx`, `scripts/size.mjs`.

Web pages and APIs, read 2026-12-21:

- https://ui-sdk.dev/docs
- https://api.github.com/repos/vercel-labs/ui
- https://api.github.com/repos/vercel-labs/ui/releases
- https://api.github.com/repos/vercel-labs/ui/contributors
- https://api.github.com/repos/vercel-labs/ui/commits
