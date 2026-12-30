"""Synthetic accounting tests only. These records are never benchmark results."""
import unittest
import trials


class TrialTests(unittest.TestCase):
    def setUp(self):
        self.plan = trials.plan(216, 2)
        step = dict(passed=True, evidence="synthetic", input_tokens=2,
                    output_tokens=3, elapsed_ms=10, cost_microusd=5)
        self.records = [dict(id=t["id"], session=str(i), environment="test",
                             model="fake", attempts=[step.copy()])
                        for i, t in enumerate(self.plan)]

    def test_block_order_and_total_usage_include_repairs_and_failures(self):
        self.assertEqual(len(self.plan), 18)
        self.assertEqual(self.plan, trials.plan(216, 2))
        self.assertNotEqual(self.plan, trials.plan(217, 2))
        item = self.records[0]
        item["attempts"].insert(0, dict(item["attempts"][0], passed=False))
        report = trials.score(self.plan, self.records)["results"][self.plan[0]["toolkit"]]
        self.assertEqual(report["input_tokens"], 14)
        self.assertEqual(report["repaired"], 1)
        self.assertEqual(report["first_pass_rate"], 5 / 6)
        self.assertEqual(report["final_pass_rate"], 1)
        item["attempts"][-1]["passed"] = False
        report = trials.score(self.plan, self.records)["results"][self.plan[0]["toolkit"]]
        self.assertEqual(report["final_pass_rate"], 5 / 6)

    def test_missing_duplicate_unpinned_and_shared_sessions_are_rejected(self):
        for rows in [self.records[:-1], self.records + self.records[:1]]:
            with self.assertRaises(ValueError):
                trials.score(self.plan, rows)
        for change in [dict(session="1"), dict(model="other"), dict(attempts=[])]:
            with self.assertRaises(ValueError):
                trials.score(self.plan, [dict(self.records[0], **change), *self.records[1:]])


if __name__ == "__main__":
    unittest.main()
