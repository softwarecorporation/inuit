import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest

from native_ui import translate


ROOT = Path(__file__).resolve().parents[2]


class NativeView(unittest.TestCase):
    def render(self, source, model, messages):
        with tempfile.TemporaryDirectory() as directory:
            d = Path(directory)
            (d / "view.svelte").write_text(translate(source), encoding="utf-8")
            (d / "model.json").write_text(json.dumps(model))
            taps = [{"key": f"press-{i+1}"} for i in range(len(messages))]
            (d / "tap.json").write_text(json.dumps(taps))
            result = subprocess.run([
                os.environ.get("INUIT", ROOT / "target/debug/inuit"), "render", d / "view.svelte",
                "--font", ROOT / "examples/fonts/Geist-Regular.ttf", "--width", "720", "--height", "540",
                "--context", d / "model.json", "--script", d / "tap.json",
                "--tree", d / "tree.json", "--snap", d / "view.png",
            ], check=True, stdout=subprocess.PIPE, text=True)
            self.assertEqual([json.loads(line)["event"] for line in result.stdout.splitlines()], messages)
            tree = json.loads((d / "tree.json").read_text())
            self.assertEqual(tree["warnings"], [])
            png = (d / "view.png").read_bytes()
            self.assertTrue(png.startswith(b"\x89PNG\r\n\x1a\n"))
            return {n["label"]: n["rect"] for n in tree["accessibility"]}, png

    def test_model_and_actions(self):
        source = '''<column padding="13" gap="7">
          <text size="heading">Trail &amp; lake: {trip.name}</text>
          <row gap="11">
            <button variant="primary" on-press="join">{label}</button>
            <button on-press="leave">Leave</button>
          </row>
        </column>'''
        boxes, first = self.render(source, {"trip": {"name": "Café"}, "label": "Join"}, ["join", "leave"])
        self.assertEqual(boxes["Trail & lake: Café"][:2], [13, 13])
        self.assertEqual(boxes["Join"][1], boxes["Leave"][1])
        self.assertLess(boxes["Join"][0], boxes["Leave"][0])
        changed, second = self.render(source, {"trip": {"name": "North"}, "label": "Enter"}, ["join", "leave"])
        self.assertIn("Trail & lake: North", changed)
        self.assertIn("Enter", changed)
        self.assertNotEqual(first, second)

    @unittest.skipUnless(os.getenv("NATIVE_SOURCE"), "set NATIVE_SOURCE to a Native SDK checkout")
    def test_upstream_window_policy(self):
        source = Path(os.environ["NATIVE_SOURCE"], "examples/window-policy/src/app.native")
        boxes, _ = self.render(source.read_text(encoding="utf-8"),
                               {"count": 17, "closes": 3, "lastClose": "Panel close received."},
                               ["open", "close", "bump", "compact", "reverse", "route"])
        self.assertIn("Panel close received.", boxes)
        self.assertLess(boxes["17"][0], boxes["3"][0])
        self.assertEqual(boxes["17"][1], boxes["3"][1])

    def test_reject_unsupported_semantics(self):
        for source in ('<scroll/>', '<text>{a + b}</text>', '<button on-press="add:1">Add</button>',
                       '<button on-press="add" disabled="true">Add</button>', '<row>lost</row>',
                       '<!DOCTYPE text><text/>'):
            with self.subTest(source=source), self.assertRaises(ValueError):
                translate(source)


if __name__ == "__main__":
    unittest.main()
