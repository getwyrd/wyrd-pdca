"""Size backstop: the mutation gate as an oversize signal (getwyrd/wyrd-pdca#305).

  (a) the C5 row's `Found N mutants to test` line and a gate timeout are recorded in
      size-signal.json;
  (b) N >= `mutants_found` or a timeout (with `mutants_timeout = 1`) is an oversize
      reason, and the §6 item it raises stops auto-iterate;
  (c) a pending (#302), absent or log-less row is "not measured", never "small";
  (d) both rules are off by default.

Run from the project root: PYTHONPATH=src python -m unittest discover -s tests
"""

from __future__ import annotations

import json
import shutil
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from pdca_harness import assemble, autoiterate, size_signal


class MutantsSignal(unittest.TestCase):
    def setUp(self) -> None:
        self.d = Path(tempfile.mkdtemp())
        (self.d / "gate-logs").mkdir()

    def tearDown(self) -> None:
        shutil.rmtree(self.d, ignore_errors=True)

    def _gate(self, *, result="fail", path_line="", log_text: str | None = "Found 333 mutants to test\n",
              rule_id="C5-mutants") -> None:
        row = {"rule_id": rule_id, "result": result, "path_line": path_line, "gating": False,
               "element": "C5", "check": "C5 mutants"}
        if log_text is not None:
            (self.d / "gate-logs" / f"{rule_id}.log").write_text(
                "# gate: C5-mutants\n# ---- combined ----\n" + log_text, encoding="utf-8")
            row["log"] = f"gate-logs/{rule_id}.log"
        (self.d / "check-gates.json").write_text(
            json.dumps({"overall": "pass", "rows": [row]}), encoding="utf-8")

    @staticmethod
    def _cfg(**t) -> SimpleNamespace:
        return SimpleNamespace(size_signal=t)

    def test_count_and_timeout_are_recorded(self) -> None:
        self._gate(result="unverifiable", path_line="gate exceeded its 7200s timeout")
        sig = size_signal.measure(self.d)
        self.assertEqual(sig["mutants_found"], 333)
        self.assertTrue(sig["mutants_timeout"])

    def test_count_over_threshold_is_an_oversize_reason(self) -> None:
        self._gate()
        reasons = size_signal.oversize_reasons(size_signal.measure(self.d),
                                               self._cfg(mutants_found=200))
        self.assertEqual(len(reasons), 1)
        self.assertIn("333 mutants", reasons[0])

    def test_count_under_threshold_is_not(self) -> None:
        self._gate(log_text="Found 64 mutants to test\n")
        self.assertEqual(size_signal.oversize_reasons(size_signal.measure(self.d),
                                                      self._cfg(mutants_found=200)), [])

    def test_timeout_is_a_reason_when_enabled(self) -> None:
        self._gate(result="unverifiable", path_line="gate exceeded its 7200s timeout",
                   log_text="Found 20 mutants to test\n")
        sig = size_signal.measure(self.d)
        self.assertEqual(size_signal.oversize_reasons(sig, self._cfg(mutants_found=200)), [])
        reasons = size_signal.oversize_reasons(sig, self._cfg(mutants_timeout=1))
        self.assertEqual(reasons, ["the mutation gate ran out its timeout on the bundle diff"])

    def test_both_rules_are_off_by_default(self) -> None:
        self._gate(result="unverifiable", path_line="gate exceeded its 7200s timeout")
        self.assertEqual(size_signal.oversize_reasons(size_signal.measure(self.d),
                                                      self._cfg()), [])

    def test_pending_absent_or_logless_rows_are_not_measured(self) -> None:
        self._gate(result="pending")
        self.assertNotIn("mutants_found", size_signal.measure(self.d))
        self._gate(rule_id="other")
        self.assertNotIn("mutants_found", size_signal.measure(self.d))
        self._gate(log_text=None)
        self.assertNotIn("mutants_found", size_signal.measure(self.d))

    def test_other_json_shapes_are_not_measured(self) -> None:
        for body in ["[]", '{"rows": 7}', '{"rows": [1]}']:
            (self.d / "check-gates.json").write_text(body, encoding="utf-8")
            with self.subTest(body=body):
                self.assertNotIn("mutants_found", size_signal.measure(self.d))

    def test_mutants_row_is_configurable(self) -> None:
        self._gate(rule_id="mut")
        sig = size_signal.measure(self.d, self._cfg(mutants_row="mut"))
        self.assertEqual(sig["mutants_found"], 333)

    def test_the_reason_stops_auto_iterate(self) -> None:
        self._gate()
        reasons = size_signal.oversize_reasons(size_signal.measure(self.d),
                                               self._cfg(mutants_found=200))
        items = [assemble.NeedsHumanItem("C4 x FAILED", assemble.IMPL),
                 assemble.NeedsHumanItem(size_signal.needs_human_text(reasons), assemble.HUMAN)]
        self.assertFalse(autoiterate.eligible(items))


if __name__ == "__main__":
    unittest.main()
