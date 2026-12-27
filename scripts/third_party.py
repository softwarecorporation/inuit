#!/usr/bin/env python3
"""Rewrites THIRD_PARTY.md from the crates Cargo would build with Inuit.

Run from the root of the repository after a dependency changes:

    cargo metadata --format-version 1 --locked > /tmp/inuit-metadata.json
    python3 scripts/third_party.py /tmp/inuit-metadata.json THIRD_PARTY.md
"""

import collections
import datetime
import json
import sys

FOUR = ("MIT", "Apache-2.0", "ISC", "BSD")


def main(metadata_path, output_path):
    metadata = json.load(open(metadata_path))
    packages = {package["name"]: package for package in metadata["packages"]}
    own = sorted(package["name"] for package in metadata["packages"] if package.get("source") is None)
    needed_by = {}
    queue = collections.deque()

    def take_from(crate):
        for dependency in packages[crate]["dependencies"]:
            name = dependency["name"]
            if dependency["kind"] in (None, "build") and name in packages and name not in own and name not in needed_by:
                needed_by[name] = crate
                queue.append(name)

    for crate in own:
        take_from(crate)
    while queue:
        take_from(queue.popleft())

    def path_to(name):
        chain = [name]
        while name in needed_by and needed_by[name] not in own:
            name = needed_by[name]
            chain.append(name)
        chain.append(needed_by.get(name, "?"))
        return " <- ".join(chain)

    rows = sorted(
        (name, packages[name]["version"], packages[name]["license"] or "none declared",
         needed_by[name] if needed_by[name] in own else "through " + needed_by[name])
        for name in needed_by
    )
    outside = [row for row in rows if not any(licence in row[2] for licence in FOUR)]
    today = datetime.date.today().isoformat()
    lines = [
        "# Third-party code", "",
        f"Every crate that Cargo builds with Inuit is listed here with the licence its",
        f"manifest declares, as read from `cargo metadata` on {today}. `scripts/third_party.py`",
        f"rewrites this file when a dependency changes. Inuit's own crates (`" + "`, `".join(own) + "`)",
        "are under the ISC licence, as `LICENSE` in the root of the repository says.", "",
        "The project rules allow four licences: MIT, Apache-2.0, ISC and BSD. Every",
        "licence below is permissive, and none asks for Inuit's source to be published.",
        "Where a crate offers a choice, Inuit takes it under MIT or Apache-2.0. A crate",
        "whose licence is none of the four would be listed at the end.", "",
        "| Crate | Version | Licence as declared | Needed by |",
        "| --- | --- | --- | --- |",
    ]
    lines += [f"| `{name}` | {version} | {licence} | {via} |" for name, version, licence, via in rows]
    lines += ["", "## Rune layout motion", "",
              "The [Rune binding](bindings/rune/src/motion.rs) adapts the default spring",
              "and exponential approximation from `spring.rs` and `math.rs` in",
              "[Anomaly Rune's `rune-motion`](https://github.com/anomalyco/rune/tree/2e1b499dfbc364ae6028f4c60e77cdf2c4dac4ac/crates/rune-motion/src).",
              "Copyright (c) 2026 Anomaly. See the [MIT licence](bindings/rune/RUNE-LICENSE)."]
    lines += ["", "## Optional Linux graphics libraries", "",
              "The [desktop GLES backend](docs/design/linux-display.md#desktop-gles) links",
              "the system's `libEGL.so.1` and `libGLESv2.so.2`. The tested Debian packages",
              "`libegl1` and `libgles2` use [libglvnd](https://gitlab.freedesktop.org/glvnd/libglvnd)",
              "1.7.0 (MIT). The system supplies the vendor driver. Inuit bundles neither",
              "the libraries nor the driver."]
    lines += ["", "## Outside the four named licences", ""]
    lines += [f"- `{name}` {version} declares `{licence}`. It reaches Inuit by this path: {path_to(name)}."
              for name, version, licence, _ in outside] or ["None."]
    open(output_path, "w").write("\n".join(lines) + "\n")
    print(f"{len(rows)} crates written to {output_path}; {len(outside)} outside the four licences")


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2])
