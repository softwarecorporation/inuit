import unittest

from inuit_payload import Broken, held_by_inauguration


class Inventory(unittest.TestCase):
    def test_missing_libraries_cannot_certify_an_empty_image(self):
        report = {"way": "inauguration", "files": ["soft"]}
        with self.assertRaises(Broken):
            held_by_inauguration(report, set(), lambda _: {"inuit-soft-add"})

    def test_empty_libraries_cannot_certify_named_files(self):
        for libraries in (None, []):
            report = {"way": "inauguration", "files": ["soft"], "libraries": libraries}
            with self.subTest(libraries=libraries), self.assertRaises(Broken):
                held_by_inauguration(report, set(), lambda _: {"inuit-soft-add"})

    def test_libraries_whose_objects_define_nothing_cannot_certify_named_files(self):
        report = {"way": "inauguration", "files": ["soft", "paint"], "libraries": ["soft", "paint"]}
        with self.assertRaises(Broken):
            held_by_inauguration(report, {"inuit_render"}, lambda _: set())

    def test_a_file_held_by_the_library_of_another_file_is_not_a_library(self):
        # `decimal` and `soft` are imported by other files, so only the library of `paint` holds their functions.
        report = {"way": "inauguration", "files": ["paint", "decimal", "soft"], "libraries": ["paint"]}
        functions = {"inuit-paint-distance", "inuit-soft-add", "inuit-decimal-read"}
        held = held_by_inauguration(report, functions, lambda library: functions)
        self.assertEqual(held["functions"], 3)

    def test_a_good_report_passes_and_counts_its_functions(self):
        report = {"way": "inauguration", "reason": None, "compiler": "in 0.9.322", "files": ["soft"], "libraries": ["soft"]}
        functions = {"inuit-soft-add", "soft-width", "inuit_render"}
        held = held_by_inauguration(report, functions, lambda library: {"inuit-soft-add", "soft-width"})
        self.assertEqual(held, {"way": "inauguration", "reason": None, "compiler": "in 0.9.322", "files": ["soft"], "functions": 2})


if __name__ == "__main__":
    unittest.main()
