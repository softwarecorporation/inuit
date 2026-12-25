import os
from pathlib import Path
import struct
import unittest

from inuit import Host


SCREEN = '''div
  input #port bind=harbour w-full h-10
  button #sail @click="depart" w-full h-10
    "Set sail"
'''


def port(frame):
    return next(e for e in frame.tree["elements"] if e["key"] == "port")


class HostTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        font = os.environ.get("INUIT_FONT")
        cls.host = Host(os.environ["INUIT_HOST"], font=Path(font).read_bytes() if font else b"")

    def test_render_and_replay(self):
        options = dict(width=180, height=96, scale=2, context={"harbour": "Troms"})
        before = self.host.render(SCREEN, **options)
        self.assertEqual(before.png[:8], b"\x89PNG\r\n\x1a\n")
        self.assertEqual(struct.unpack(">II", before.png[16:24]), (360, 192))
        self.assertTrue(before.png.endswith(b"IEND\xaeB`\x82"))
        self.assertEqual(port(before)["text"], "Troms")
        self.assertEqual(before.events, [])

        steps = [{"x": 90, "y": 60}, {"press": "tab"}, {"type": "ø"}]
        after = self.host.render(SCREEN, steps=steps, **options)
        self.assertEqual(after.events[0]["event"], "depart")
        self.assertEqual(after.events[1]["focus"], "#port")
        self.assertEqual(after.events[2]["change"], "Tromsø")
        self.assertEqual(port(after)["text"], "Tromsø")
        self.assertNotEqual(before.png, after.png)
        self.assertEqual(self.host.render(SCREEN, steps=[], **options), before)

    def test_large_replay_then_small_replay(self):
        options = dict(width=180, height=96, context={"harbour": ""})
        tap = {"x": 90, "y": 60}
        large = self.host.render(SCREEN, steps=[tap] * 160, **options)
        small = self.host.render(SCREEN, steps=[tap], **options)
        self.assertEqual([e["event"] for e in large.events], ["depart"] * 160)
        self.assertEqual(small.events, large.events[:1])
        self.assertEqual(small.tree, large.tree)
        self.assertEqual(small.png, large.png)

    def test_invalid_inputs(self):
        for values, message in [
            ({"scale": 0}, "invalid screen dimensions or scale"),
            ({"context": []}, "context must be a JSON object"),
            ({"steps": [{"press": "anchor"}]}, "unsupported key `anchor`"),
            ({"steps": [{"x": 1}]}, "expected finite x and y"),
        ]:
            with self.subTest(values=values), self.assertRaisesRegex(ValueError, message):
                self.host.render(SCREEN, width=180, height=96, **values)
