"""Plan-exit size budget (getwyrd/wyrd-pdca#310, stdlib unittest).

  (a) the budget is [driver.size_signal] logic_kb / logic_files, and the sizer prompt
      states it (and its cache key moves with it);
  (b) size_budget.over reads the verdict's estimates; an old-shape or stub verdict is
      never "over";
  (c) size_budget_guard = hold blocks Do on an over-budget verdict; warn reports; a
      `Size budget: accepted — <why>` line clears it, a bare "accepted" does not;
  (d) a stub sizer under hold says so instead of silently passing; BUILT never holds;
  (e) the Act sizing column shows the logic outcome and the sizer's estimate.

Run from the project root: PYTHONPATH=src python -m unittest discover -s tests
"""

from __future__ import annotations

import contextlib
import io
import json
import shutil
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from pdca_harness import act, leaves, plan_policy, size_budget
from pdca_harness.config import Config, LeafConfig


def _cfg(root: Path, guard: str = "hold", mode: str = "command") -> Config:
    cfg = Config(
        root=root, bundle_root=root / "results", process_dir=root / "process",
        templates_dir=root / "templates", default_branch="main", tracker_system="github",
        tracker_url="", issue_id_example="#1",
        builder=LeafConfig(mode="stub", family="claude"),
        reviewer=LeafConfig(mode="stub", family="codex"),
    )
    cfg.size_signal = {"logic_kb": 150, "logic_files": 15}
    cfg.size_budget_guard = guard
    cfg.sizer = LeafConfig(mode=mode, family="claude")
    return cfg


OVER = {"band": "oversized", "logic_kb_estimate": 220, "logic_files_estimate": 9,
        "over_budget": True, "budget_basis": "three handlers in gateway-s3/src/lib.rs"}
UNDER = {"band": "ok", "logic_kb_estimate": 40, "logic_files_estimate": 3,
         "over_budget": False}


class _Base(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp())
        self.d = self.tmp / "results" / "issue_7"
        self.d.mkdir(parents=True)
        self.brief("- **Slug:** s\n")

    def tearDown(self) -> None:
        shutil.rmtree(self.tmp, ignore_errors=True)

    def brief(self, text: str) -> None:
        (self.d / "brief.md").write_text(text, encoding="utf-8")


class Budget(_Base):
    def test_budget_and_prompt(self) -> None:
        cfg = _cfg(self.tmp)
        self.assertEqual(size_budget.budget(cfg), (150, 15))
        prompt = leaves._sizer_prompt(self.d, cfg)
        self.assertIn("150 KB and 15 production files", prompt)
        self.assertIn("logic_kb_estimate", prompt)
        cfg.size_signal = {}
        self.assertNotIn("SIZE BUDGET", leaves._sizer_prompt(self.d, cfg))

    def test_cache_key_moves_with_the_budget(self) -> None:
        cfg = _cfg(self.tmp)
        k1 = leaves._sizer_key(self.d, cfg, self.d / "brief.md")
        cfg.size_signal = {"logic_kb": 100, "logic_files": 15}
        self.assertNotEqual(k1, leaves._sizer_key(self.d, cfg, self.d / "brief.md"))

    def test_cache_key_moves_with_the_document_globs(self) -> None:
        cfg = _cfg(self.tmp)
        key = lambda: leaves._sizer_key(self.d, cfg, self.d / "brief.md")
        unset = key()
        cfg.size_signal = {**cfg.size_signal, "doc_globs": []}
        self.assertEqual(unset, key())
        cfg.size_signal = {**cfg.size_signal, "doc_globs": ["*.md"]}
        self.assertNotEqual(unset, key())

    def test_over(self) -> None:
        cfg = _cfg(self.tmp)
        self.assertIn("~220 KB logic estimated ≥ 150 KB", size_budget.over(OVER, cfg))
        self.assertEqual(size_budget.over(UNDER, cfg), "")
        self.assertIn("files", size_budget.over({"logic_files_estimate": 15}, cfg))
        self.assertEqual(size_budget.over({"band": "oversized"}, cfg), "")  # old shape
        self.assertEqual(size_budget.over(None, cfg), "")
        self.assertEqual(size_budget.over({"logic_kb_estimate": "lots"}, cfg), "")

    def test_calibration_scale(self) -> None:
        cfg = _cfg(self.tmp)
        self.assertEqual(size_budget.over(UNDER, cfg), "")
        cfg.sizing = {"budget_scale_kb": 4}
        self.assertIn("x4 calibrated: ~160", size_budget.over(UNDER, cfg))
        cfg.sizing = {"budget_scale_kb": "big", "budget_scale_files": -1}
        self.assertEqual(size_budget.over(UNDER, cfg), "")  # garbled scale reads 1.0
        cfg.sizing = {"budget_scale_files": 5}
        self.assertIn("production files estimated (x5: ~15)", size_budget.over(UNDER, cfg))

    def test_structure_as_second_witness(self) -> None:
        cfg = _cfg(self.tmp)
        cfg.sizing = {"budget_scale_kb": 2, "budget_requires_structural": True}
        scaled = {"logic_kb_estimate": 80, "logic_files_estimate": 3}
        self.assertTrue(size_budget.over(scaled, cfg, structural_oversized=True))
        self.assertEqual(size_budget.over(scaled, cfg, structural_oversized=False), "")
        self.assertTrue(size_budget.over(scaled, cfg))  # unknown structure does not gate
        self.assertTrue(size_budget.over(OVER, cfg, structural_oversized=False),
                        "the model's own over_budget stands alone")

    def test_accepted_needs_a_reason_in_the_apriori_text(self) -> None:
        bp = self.d / "brief.md"
        self.brief("- **Size budget:** accepted — one migration, cannot ship half\n")
        self.assertEqual(size_budget.accepted(bp), "one migration, cannot ship half")
        self.brief("- **Size budget:** accepted\n")
        self.assertIsNone(size_budget.accepted(bp))
        self.brief("- **Slug:** s\n\n## Iteration 2 — carry-forward (from the previous "
                   "attempt)\n- **Size budget:** accepted — sneaked in\n")
        self.assertIsNone(size_budget.accepted(bp))


class Policy(_Base):
    def _reasons(self, cfg: Config, verdict: dict | None, *, before_do: bool = True):
        with mock.patch.object(leaves, "run_sizer", return_value=verdict) as rs, \
             contextlib.redirect_stderr(io.StringIO()):
            out = plan_policy.budget_reasons(self.d, cfg, before_do=before_do)
        return out, rs

    def test_hold_blocks_an_over_budget_verdict(self) -> None:
        reasons, _ = self._reasons(_cfg(self.tmp), OVER)
        self.assertEqual([r.code for r in plan_policy.blocking(reasons)], ["over-budget"])
        self.assertIn("pdca split", reasons[0].detail)

    def test_under_budget_passes(self) -> None:
        self.assertEqual(self._reasons(_cfg(self.tmp), UNDER)[0], [])

    def test_warn_reports_without_blocking(self) -> None:
        reasons, _ = self._reasons(_cfg(self.tmp, guard="warn"), OVER)
        self.assertEqual([r.code for r in reasons], ["over-budget-warn"])
        self.assertEqual(plan_policy.blocking(reasons), [])

    def test_a_typo_warns_rather_than_blocks(self) -> None:
        reasons, _ = self._reasons(_cfg(self.tmp, guard="hodl"), OVER)
        self.assertEqual(plan_policy.blocking(reasons), [])

    def test_accepted_clears_the_hold(self) -> None:
        self.brief("- **Size budget:** accepted — one schema migration\n")
        reasons, _ = self._reasons(_cfg(self.tmp), OVER)
        self.assertEqual([r.code for r in reasons], ["over-budget-accepted"])
        self.assertEqual(plan_policy.blocking(reasons), [])

    def test_off_and_built_never_consult_the_sizer(self) -> None:
        _, rs = self._reasons(_cfg(self.tmp, guard="off"), OVER)
        rs.assert_not_called()
        reasons, rs = self._reasons(_cfg(self.tmp), OVER, before_do=False)
        self.assertEqual(reasons, [])
        rs.assert_not_called()

    def test_a_stub_sizer_under_hold_says_so(self) -> None:
        reasons, rs = self._reasons(_cfg(self.tmp, mode="stub"), OVER)
        rs.assert_not_called()
        self.assertEqual([r.code for r in reasons], ["over-budget-unchecked"])
        self.assertEqual(plan_policy.blocking(reasons), [])

    def test_a_failed_sizer_does_not_hold(self) -> None:
        self.assertEqual(self._reasons(_cfg(self.tmp), None)[0], [])


class ActColumn(_Base):
    def test_logic_outcome_and_sizer_estimate(self) -> None:
        (self.d / "size-signal.json").write_text(json.dumps(
            {"patch_bytes": 300 * 1024, "patch_files": 20, "rounds": 2,
             "logic_bytes": 160 * 1024, "logic_files": 8}), encoding="utf-8")
        (self.d / "sizing.json").write_text(json.dumps(OVER), encoding="utf-8")
        est, out = act._size_column(self.d, _cfg(self.tmp))
        self.assertIn("sizer ~220 KB / ~9 file(s) OVER", est)
        self.assertIn("(logic 160 KB / 8 file(s))", out)


if __name__ == "__main__":
    unittest.main()
