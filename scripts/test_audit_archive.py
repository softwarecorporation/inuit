import unittest

from inuit_payload import Broken, members


class Archive(unittest.TestCase):
    def test_truncated_members_are_not_a_complete_inventory(self):
        header = b"!<arch>\n" + b"test.o/".ljust(48) + b"2".ljust(10) + b"`\n"
        self.assertEqual(list(members(header + b"ab", "fixture.a")), [b"ab"])
        for data in (header + b"a", header + b"abx"):
            with self.subTest(length=len(data)), self.assertRaises(Broken):
                list(members(data, "fixture.a"))

    def test_a_partial_header_at_the_end_is_refused(self):
        header = b"!<arch>\n" + b"test.o/".ljust(48) + b"2".ljust(10) + b"`\n"
        with self.assertRaises(Broken):
            list(members(header + b"ab" + b"x" * 59, "fixture.a"))

    def test_bytes_left_that_are_not_a_header_are_refused(self):
        header = b"!<arch>\n" + b"test.o/".ljust(48) + b"2".ljust(10) + b"`\n"
        with self.assertRaises(Broken):
            list(members(header + b"ab" + b"x" * 60, "fixture.a"))

    def test_padding_after_an_odd_sized_member_is_not_an_error(self):
        header = b"!<arch>\n" + b"test.o/".ljust(48) + b"1".ljust(10) + b"`\n"
        self.assertEqual(list(members(header + b"a\n", "fixture.a")), [b"a"])


if __name__ == "__main__":
    unittest.main()
