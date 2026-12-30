"""Calibration against the existing source fixtures. No generated code runs."""
from pathlib import Path
import unittest
from static_review import missing_checks
from trials import ROOT, TASKS


class StaticReviewTests(unittest.TestCase):
    def test_reference_markers_and_empty_response(self):
        for task in TASKS:
            recipe = ROOT / "recipes" / task
            for kit, files in [
                ("Canto", [recipe / "view.ui", recipe / "view.css"]),
                ("React", [Path(__file__).with_name(task + ".jsx")]),
                ("Qt Quick", [Path(__file__).with_name(task + ".qml")]),
            ]:
                text = "".join("```\n" + p.read_text() + "\n```\n" for p in files)
                with self.subTest(task=task, toolkit=kit):
                    self.assertEqual(missing_checks(task, kit, text), [])
                    self.assertIn("fence", missing_checks(task, kit, ""))


if __name__ == "__main__":
    unittest.main()
