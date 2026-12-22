import unittest
from unittest import mock

import inuit_payload


class Fixtures(unittest.TestCase):
    def test_main_checks_the_real_image_without_running_the_fixtures(self):
        names = (
            "test_flatten_keeps_each_part_at_its_own_address",
            "test_an_entry_of_inauguration_takes_the_name_of_the_guest",
            "test_the_inventory_is_taken_from_the_objects_the_build_wrote",
            "test_the_payload_is_refused_when_the_image_lost_a_function_of_a_library",
            "test_nothing_is_written_while_a_rule_is_broken",
            "test_the_report_is_read_from_the_folder_given",
            "test_the_folder_of_the_build_is_found_in_what_cargo_said",
        )
        with mock.patch.multiple(inuit_payload, **{name: mock.DEFAULT for name in names}) as fixtures:
            with mock.patch.object(inuit_payload, "check", return_value={}) as check, mock.patch("builtins.print"):
                inuit_payload.main("image", "flat", "manifest", "compiler", "out_dir")
        check.assert_called_once_with("image", "flat", "manifest", "compiler", "out_dir")
        for fixture in fixtures.values():
            fixture.assert_not_called()

    def test_flatten_keeps_each_part_at_its_own_address(self):
        inuit_payload.test_flatten_keeps_each_part_at_its_own_address()

    def test_an_entry_of_inauguration_takes_the_name_of_the_guest(self):
        inuit_payload.test_an_entry_of_inauguration_takes_the_name_of_the_guest()

    def test_the_inventory_is_taken_from_the_objects_the_build_wrote(self):
        inuit_payload.test_the_inventory_is_taken_from_the_objects_the_build_wrote()

    def test_the_payload_is_refused_when_the_image_lost_a_function_of_a_library(self):
        inuit_payload.test_the_payload_is_refused_when_the_image_lost_a_function_of_a_library()

    def test_nothing_is_written_while_a_rule_is_broken(self):
        inuit_payload.test_nothing_is_written_while_a_rule_is_broken()

    def test_the_report_is_read_from_the_folder_given(self):
        inuit_payload.test_the_report_is_read_from_the_folder_given()

    def test_the_folder_of_the_build_is_found_in_what_cargo_said(self):
        inuit_payload.test_the_folder_of_the_build_is_found_in_what_cargo_said()


if __name__ == "__main__":
    unittest.main()
