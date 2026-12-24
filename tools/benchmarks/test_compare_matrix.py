# SPDX-License-Identifier: GPL-3.0-only
import json
import unittest

import compare_matrix


def run(update, pixels="aa", passes=1, **more):
    line = {"workload": "hover", "pixels": pixels, "metrics": {"update": update, "passes": passes, **more}}
    return compare_matrix.parse("adapter line\n" + json.dumps(line) + "\n")


def marked(before, after):
    return {row[1] for row in compare_matrix.compare(before, after)[0] if row[5]}


class CompareMatrixTests(unittest.TestCase):
    def test_compares_the_two_builds_of_each_round(self):
        # The machine speeds up all along: each round still finds the second build 10 faster.
        before = [run(1000 - 40 * i) for i in range(6)]
        after = [run(990 - 40 * i - i % 2) for i in range(6)]
        rows, problems, _ = compare_matrix.compare(before, after)
        self.assertEqual(rows[0], ("hover", "update", 900, -10.5, -10.5 / 900, True))
        self.assertEqual(problems, [])
        # One round that disagrees leaves it unmarked.
        self.assertEqual(marked(before, [*after[:5], run(before[5]["hover"][1]["update"] + 1)]), set())

    def test_times_need_six_rounds_and_more_than_one_percent(self):
        def both(rounds, after):
            return marked([run(1000, gpu_ms=2.0)] * rounds, [run(after, gpu_ms=2.0 * after / 1000)] * rounds)

        self.assertEqual(both(5, 900), set())
        self.assertEqual(both(6, 900), {"update", "gpu_ms"})
        self.assertEqual(both(6, 995), set())

    def test_a_count_needs_neither(self):
        self.assertEqual(marked([run(1000, draws=288, blits=0)], [run(1009, draws=290, blits=1)]), {"draws", "blits"})

    def test_compares_the_slowest_frame_by_instructions_only(self):
        slow = marked([run(1, update_max=10, cpu_ms_max=1)] * 6, [run(1, update_max=20, cpu_ms_max=9)] * 6)
        self.assertEqual(slow, {"update_max"})

    def test_names_what_was_not_measured(self):
        rows, _, missing = compare_matrix.compare([run(None, gpu_ms=1)], [run(None, gpu_ms=1)])
        self.assertNotIn("update", {row[1] for row in rows})
        self.assertIn("update", missing)
        self.assertNotIn("gpu_ms", missing)

    def test_reports_changed_and_unstable_pixels(self):
        problems = compare_matrix.compare([run(1), run(1)], [run(1, "bb"), run(1, "cc")])[1]
        self.assertEqual(problems, ["hover: pixels differ between runs of after", "hover: pixels differ between the builds"])

    def test_reports_a_workload_only_one_build_has(self):
        both = {**run(1), **{"scroll": ("aa", {"update": 1})}}
        self.assertEqual(compare_matrix.compare([run(1)], [both])[1], ["scroll: only in after"])
        self.assertEqual(compare_matrix.compare([both], [run(1)])[1], ["scroll: only in before"])

    def test_alternates_which_build_runs_first(self):
        self.assertEqual(compare_matrix.order(3), [0, 1, 1, 0, 0, 1])


if __name__ == "__main__":
    unittest.main()
