"""On macOS: python3 crates/inuit-host/tests/replay.py target/debug"""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
from uuid import UUID


SCREEN = '''div
  input #search bind=query w-full h-10
  button #save @click="save" w-full h-10 p-2
    "Save"
  button #blocked @click="blocked" disabled w-full h-10 p-2
    "Unavailable"
'''

HELPER = r'''
#include "inuit_host.h"
#include <assert.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static InuitHostBytes bytes(const char *s) {
    return (InuitHostBytes){(const uint8_t *)s, strlen(s)};
}

static void save(const char *name, InuitHostBuffer b) {
    FILE *f = fopen(name, "wb");
    assert(f && fwrite(b.data, 1, b.capacity, f) == b.capacity && !fclose(f));
}

int main(int argc, char **argv) {
    InuitHostReplayRequest r = {0};
    InuitHostReplayReport out;
    r.frame.version = INUIT_HOST_VERSION;
    r.frame.kind = INUIT_HOST_TEMPLATE;
    r.frame.screen = bytes(argv[1]);
    r.frame.context = bytes(argv[2]);
    r.frame.width = 200;
    r.frame.height = 160;
    r.frame.scale = 2;
    r.steps = bytes(argv[3]);
    assert(inuit_host_replay(&r, &out) == INUIT_HOST_NO_ROOM);
    r.frame.png = (InuitHostBuffer){malloc(out.frame.png_len), out.frame.png_len};
    r.frame.tree = (InuitHostBuffer){malloc(out.frame.tree_len), out.frame.tree_len};
    r.events = (InuitHostBuffer){malloc(out.events_len), out.events_len};
    assert(inuit_host_replay(&r, &out) == INUIT_HOST_OK);
    assert(out.frame.code == INUIT_HOST_OK && out.frame.png_len == r.frame.png.capacity);
    assert(out.frame.tree_len == r.frame.tree.capacity && out.events_len == r.events.capacity);
    save("host.png", r.frame.png);
    save("host.json", r.frame.tree);
    if (out.events_len) fwrite(r.events.data, 1, out.events_len, stdout);
    free(r.frame.png.data);
    free(r.frame.tree.data);
    free(r.events.data);
}
'''


def normalized(data):
    for line in data.splitlines(keepends=True):
        event = json.loads(line)
        if event["type"] == "change":
            uid = UUID(event["id"])
            assert uid.version == 4
            line = line.replace(str(uid).encode(), b"UUID", 1)
        yield line


def check(bin_dir, tmp):
    include = Path(__file__).resolve().parents[1] / "include"
    (tmp / "check.c").write_text(HELPER)
    subprocess.run(["cc", "-I", include, "check.c", bin_dir / "libinuit_host.a", "-o", "check",
                    "-framework", "AppKit", "-framework", "Metal", "-framework", "QuartzCore",
                    "-framework", "Security", "-liconv"], cwd=tmp, check=True)
    context = '{"query":""}'
    (tmp / "screen.inui").write_text(SCREEN)
    (tmp / "context.json").write_text(context)

    def hosted(steps):
        return subprocess.check_output(["./check", SCREEN, context, json.dumps(steps, ensure_ascii=False)], cwd=tmp)

    def compare(steps):
        for name in ("after.png", "after.json"):
            (tmp / name).unlink(missing_ok=True)
        (tmp / "steps.json").write_text(json.dumps(steps, ensure_ascii=False), encoding="utf-8")
        cli = subprocess.check_output([
            bin_dir / "inuit", "render", "screen.inui", "--context", "context.json",
            "--width", "200", "--height", "160", "--scale", "2", "--script", "steps.json",
            "--snap", "before.png", "--tree", "before.json", "--after", "after.png",
            "--after-tree", "after.json"], cwd=tmp)
        actual = hosted(steps)
        assert list(normalized(actual)) == list(normalized(cli)), (steps, actual, cli)
        frame = "after" if (tmp / "after.png").exists() else "before"
        for ext in ("png", "json"):
            assert (tmp / f"host.{ext}").read_bytes() == (tmp / f"{frame}.{ext}").read_bytes(), (steps, ext)
        return [json.loads(line) for line in actual.splitlines()]

    assert compare([]) == []
    elements = json.loads((tmp / "before.json").read_bytes())["elements"]

    def tap(key):
        x, y, w, h = next(e["rect"] for e in elements if e.get("key") == key)
        return {"x": x + w / 2, "y": y + h / 2}

    assert hosted([tap("blocked")]) == b""
    for ext in ("png", "json"):
        assert (tmp / f"host.{ext}").read_bytes() == (tmp / f"before.{ext}").read_bytes()
    steps = [tap("save"), {"press": "tab"}, {"type": "café"}, {"press": "backspace"}, {"press": "enter"}]
    for end in range(1, len(steps) + 1):
        events = compare(steps[:end])
    assert events[0]["event"] == "save" and events[1]["focus"] == "#search"
    assert [e["change"] for e in events if e["type"] == "change"] == ["café", "caf"]


if __name__ == "__main__":
    with tempfile.TemporaryDirectory() as directory:
        check(Path(sys.argv[1]).resolve(), Path(directory))
