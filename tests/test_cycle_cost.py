"""Cycle cost in the Act index (getwyrd/wyrd-pdca#306, stdlib unittest).

  (a) per-bundle cost sums gate `duration_secs` and leaf `elapsed` over every round
      (archived iteration-v*/ plus the live root), and keeps the slowest single run;
  (b) a bundle with no timing data is "not measured", never 0;
  (c) a gate run over its `budget_secs` is flagged on the index line;
  (d) the trend groups runs by the month in the gate log header and flags a month whose
      median grew past 1.5x the previous one, given enough samples;
  (e) render_index leads with the trend block and carries the cost line per bundle.

Run from the project root: PYTHONPATH=src python -m unittest discover -s tests
"""

from __future__ import annotations

import json
import shutil
import tempfile
import unittest
from pathlib import Path

from pdca_harness import act, cost


def _round(d: Path, month: str, gates: dict[str, float], leaves: dict[str, float]) -> None:
    (d / "gate-logs").mkdir(parents=True, exist_ok=True)
    rows = []
    for rid, secs in gates.items():
        (d / "gate-logs" / f"{rid}.log").write_text(
            f"# gate: {rid}\n# start: {month}-15T10:00:00+00:00\n# duration_secs: {secs}\n",
            encoding="utf-8")
        rows.append({"rule_id": rid, "result": "pass", "duration_secs": secs,
                     "log": f"gate-logs/{rid}.log"})
    rows.append({"rule_id": "", "result": "none"})  # a matrix placeholder row
    (d / "check-gates.json").write_text(json.dumps({"rows": rows}), encoding="utf-8")
    for leaf, secs in leaves.items():
        (d / f"{leaf}.memory.jsonl").write_text(
            '{"event": "spawn"}\n' + "".join(
                json.dumps({"elapsed": e}) + "\n" for e in (secs / 2, secs)),
            encoding="utf-8")


class BundleCost(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp())

    def tearDown(self) -> None:
        shutil.rmtree(self.tmp, ignore_errors=True)

    def _bundle(self, name: str = "issue_1") -> Path:
        b = self.tmp / name
        _round(b / "iteration-v1", "2026-11", {"C5": 600, "C4": 300}, {"build": 1200})
        _round(b / "iteration-v2", "2026-11", {"C5": 900, "C4": 310}, {"build": 600})
        _round(b, "2026-12", {"C5": 100, "C4": 290}, {"build": 300})
        return b

    def test_sums_every_round_and_keeps_the_slowest_run(self) -> None:
        c = cost.bundle_cost(self._bundle())
        self.assertEqual(c["rounds"], 3)
        self.assertEqual(c["gates"], {"C5": 1600, "C4": 900})
        self.assertEqual(c["gates_max"]["C5"], 900)
        self.assertEqual(c["leaves"], {"build": 2100})

    def test_rounds_are_ordered_numerically(self) -> None:
        b = self._bundle()
        _round(b / "iteration-v10", "2026-12", {"C5": 1}, {})
        names = [r.name for r in cost.rounds(b)]
        self.assertEqual(names, ["iteration-v1", "iteration-v2", "iteration-v10", "issue_1"])

    def test_unmeasured_bundle_is_none_not_zero(self) -> None:
        b = self.tmp / "issue_2"
        b.mkdir()
        self.assertIsNone(cost.bundle_cost(b))
        self.assertEqual(cost.line(None), "- cost: — (not measured)")

    def test_garbled_files_are_skipped(self) -> None:
        b = self.tmp / "issue_3"
        b.mkdir()
        (b / "check-gates.json").write_text("{not json", encoding="utf-8")
        (b / "build.memory.jsonl").write_text("garbage\n{\"elapsed\": \"x\"}\n", encoding="utf-8")
        self.assertIsNone(cost.bundle_cost(b))

    def test_other_json_shapes_are_not_measured(self) -> None:
        for i, body in enumerate(["[]", "42", '{"rows": 7}', '{"rows": [1, "x"]}']):
            b = self.tmp / f"issue_shape{i}"
            b.mkdir()
            (b / "check-gates.json").write_text(body, encoding="utf-8")
            with self.subTest(body=body):
                self.assertIsNone(cost.bundle_cost(b))

    def test_over_budget_is_flagged(self) -> None:
        c = cost.bundle_cost(self._bundle())
        out = cost.line(c, {"C5": 800, "C4": 400})
        self.assertIn("over budget: C5 15m00s > 13m20s", out)
        self.assertNotIn("C4 ", out.split("over budget")[1])
        self.assertNotIn("over budget", cost.line(c, {"C5": 1000}))

    def test_budgets_read_from_gate_rows(self) -> None:
        self.assertEqual(cost.budgets([{"id": "C5", "budget_secs": 1800}, {"id": "C4"},
                                       {"id": "X", "budget_secs": "bad"}]), {"C5": 1800.0})

    def test_trend_groups_by_log_month_and_flags_growth(self) -> None:
        bundles = []
        for i, (month, secs) in enumerate([("2026-10", 100)] * 3 + [("2026-11", 200)] * 3):
            b = self.tmp / f"issue_t{i}"
            _round(b, month, {"C5": secs}, {})
            bundles.append(b)
        out = "\n".join(cost.trend_lines(bundles))
        self.assertIn("| C5 | 1m40s (n3) | 3m20s (n3) |", out)
        self.assertIn("⚠ C5: 2026-11 median 3m20s is 2.0×", out)

    def test_too_few_samples_do_not_flag(self) -> None:
        bundles = []
        for i, (month, secs) in enumerate([("2026-10", 100), ("2026-11", 900)]):
            b = self.tmp / f"issue_s{i}"
            _round(b, month, {"C5": secs}, {})
            bundles.append(b)
        self.assertNotIn("⚠", "\n".join(cost.trend_lines(bundles)))

    def test_render_index_leads_with_trend_and_carries_cost(self) -> None:
        b = self._bundle()
        e = act.ActEntry(bundle=b, cost=cost.bundle_cost(b))
        out = act.render_index([e], {}, trend=["## Cycle cost trend", "| x |"],
                               budgets={"C5": 800})
        self.assertLess(out.index("## Cycle cost trend"), out.index("## issue_1"))
        self.assertIn("- cost: 3 round(s), gates 41m40s (slowest C5 26m40s)", out)
        self.assertIn("over budget", out)

    def test_extract_attaches_cost_even_without_a_summary(self) -> None:
        b = self._bundle()
        e = act._extract(b / "SUMMARY.md", b)
        self.assertEqual(e.cost["rounds"], 3)


class RetrySpawns(unittest.TestCase):
    def test_elapsed_is_summed_across_spawns(self) -> None:
        import tempfile
        from pdca_harness import cost
        with tempfile.TemporaryDirectory() as t:
            p = Path(t) / "check-review.memory.jsonl"
            lines = [{"event": "spawn"}, {"elapsed": 300.0}, {"elapsed": 600.0},
                     {"event": "spawn"}, {"elapsed": 30.0}, {"elapsed": 60.0}]
            p.write_text("\n".join(json.dumps(x) for x in lines) + "\n", encoding="utf-8")
            self.assertEqual(cost._leaf_elapsed(p), 660.0)
            p.write_text(json.dumps({"event": "spawn"}) + "\n", encoding="utf-8")
            self.assertIsNone(cost._leaf_elapsed(p))


if __name__ == "__main__":
    unittest.main()
