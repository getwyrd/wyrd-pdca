"""Settled-round gate rows — the two-pass Check (getwyrd/wyrd-pdca#302, stdlib unittest).

A ``rounds = "settled"`` row is skipped on an auto-iterate round that will be rebuilt and
run once, on the round that goes to the human:

  (a) Pass A (``defer_settled``) records a settled row PENDING without running it; an
      ``"every"`` row runs as before; an unknown ``rounds`` value fails closed to "every";
  (b) Pass B (``gates.run_settled``) runs only the pending rows, splices them in place and
      keeps Pass A's gate logs;
  (c) a pending row is a §6 NEEDS-HUMAN item (no_verdict) so a leak blocks accept, and a
      gating settled row that FAILS in Pass B is an IMPL item — it still rebuilds;
  (d) ``settle.settle`` re-runs the reviewer only when a settled row is not green;
  (e) the flow decides on Pass A, settles only when it would hand over, then decides once
      more; ``driver.run_issue`` settles a leaked pending row outside a deferring flow.

Deterministic real gate commands (touch a marker file) — no Claude / Docker. Run from the
project root: PYTHONPATH=src python -m unittest discover -s tests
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

from pdca_harness import assemble, driver, flow, gates, settle, state
from pdca_harness.config import Config, LeafConfig


def _cfg(root: Path, checks: list[dict]) -> Config:
    cfg = Config(
        root=root, bundle_root=root / "results", process_dir=root / "process",
        templates_dir=root / "templates", default_branch="main", tracker_system="github",
        tracker_url="", issue_id_example="#1",
        builder=LeafConfig(mode="stub", family="claude"),
        reviewer=LeafConfig(mode="stub", family="codex"),
    )
    cfg.gates_checks = checks
    return cfg


def _row(rid: str, cmd: str, *, rounds: str | None = None, gating: bool = False,
         tier: str = "C5") -> dict:
    r = {"id": rid, "tier": tier, "label": rid, "cmd": cmd, "scope": "bundle",
         "gating": gating}
    if rounds is not None:
        r["rounds"] = rounds
    return r


class _Base(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp())
        self.marker = self.tmp / "ran"

    def tearDown(self) -> None:
        shutil.rmtree(self.tmp, ignore_errors=True)

    def _bundle(self, cfg: Config) -> Path:
        d = cfg.bundle("7")
        d.mkdir(parents=True)
        (d / "brief.md").write_text("- **Slug:** s\n", encoding="utf-8")
        (d / "patch.diff").write_text("--- a\n+++ b\n", encoding="utf-8")
        return d

    def _rows(self, d: Path) -> dict[str, dict]:
        rec = json.loads((d / "check-gates.json").read_text(encoding="utf-8"))
        return {r["rule_id"]: r for r in rec["rows"] if r.get("rule_id")}

    def _quiet(self):
        return contextlib.ExitStack()


class PassA(_Base):
    def test_settled_row_is_pending_and_not_run(self) -> None:
        cfg = _cfg(self.tmp, [_row("every", "true"),
                              _row("slow", f"touch {self.marker}", rounds="settled")])
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
        rows = self._rows(d)
        self.assertEqual(rows["every"]["result"], "pass")
        self.assertEqual(rows["slow"]["result"], settle.PENDING)
        self.assertEqual(rows["slow"]["path_line"], settle.PENDING_REASON)
        self.assertFalse(self.marker.exists(), "a settled row must not run in Pass A")
        self.assertEqual(settle.pending_ids(d), frozenset({"slow"}))

    def test_without_deferral_settled_row_runs_in_the_first_pass(self) -> None:
        cfg = _cfg(self.tmp, [_row("slow", f"touch {self.marker}", rounds="settled")])
        d = self._bundle(cfg)  # defer_settled_rows defaults to False (`pdca run`)
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
        self.assertTrue(self.marker.exists())
        self.assertEqual(self._rows(d)["slow"]["result"], "pass")

    def test_unknown_rounds_value_fails_closed_to_every(self) -> None:
        cfg = _cfg(self.tmp, [_row("typo", f"touch {self.marker}", rounds="setled")])
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            gates.run_gates(d, cfg)
        self.assertTrue(self.marker.exists(), "a typo must make the row run, not skip it")
        self.assertIn("unknown rounds", err.getvalue())

    def test_pending_does_not_count_as_a_gating_fail(self) -> None:
        cfg = _cfg(self.tmp, [_row("slow", "false", rounds="settled", gating=True)])
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        with contextlib.redirect_stderr(io.StringIO()):
            result = gates.run_gates(d, cfg)
        self.assertEqual(result["overall"], "pass")


class PassB(_Base):
    def _pass_a(self, checks: list[dict]) -> tuple[Config, Path]:
        cfg = _cfg(self.tmp, checks)
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
        return cfg, d

    def test_run_settled_splices_the_row_and_keeps_pass_a_logs(self) -> None:
        cfg, d = self._pass_a([_row("every", "echo every-ran"),
                               _row("slow", f"touch {self.marker}; echo slow-ran",
                                    rounds="settled")])
        every_log = d / gates.GATE_LOGS_DIR / "every.log"
        self.assertTrue(every_log.exists())
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_settled(d, cfg, frozenset({"slow"}))
        rows = self._rows(d)
        self.assertEqual(rows["slow"]["result"], "pass")
        self.assertEqual(rows["every"]["result"], "pass")
        self.assertTrue(self.marker.exists())
        self.assertTrue(every_log.exists(), "Pass B must not clear Pass A's logs")
        self.assertTrue((d / gates.GATE_LOGS_DIR / "slow.log").exists())
        self.assertEqual(settle.pending_ids(d), frozenset())
        self.assertEqual(list(rows), list(self._rows(d)), "row order is preserved")

    def test_pending_row_is_a_no_verdict_needs_human_item(self) -> None:
        cfg, d = self._pass_a([_row("slow", "true", rounds="settled")])
        items = [it for it in assemble.collect_needs_human(d, cfg) if "deferred to the settled round" in it.text]
        self.assertEqual(len(items), 1)
        self.assertEqual(items[0].kind, assemble.HUMAN)
        self.assertTrue(items[0].no_verdict)
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_settled(d, cfg, frozenset({"slow"}))
        self.assertFalse([it for it in assemble.collect_needs_human(d, cfg)
                          if "deferred to the settled round" in it.text])

    def test_a_gating_settled_row_that_fails_is_impl_work(self) -> None:
        cfg, d = self._pass_a([_row("ci", "false", rounds="settled", gating=True,
                                    tier="C4")])
        with contextlib.redirect_stderr(io.StringIO()):
            result = gates.run_settled(d, cfg, frozenset({"ci"}))
        self.assertEqual(result["overall"], "fail")
        failed = [it for it in assemble.collect_needs_human(d, cfg) if "FAILED (gating)" in it.text]
        self.assertEqual([it.kind for it in failed], [assemble.IMPL])


class Settle(_Base):
    def _run(self, cmd: str) -> mock.MagicMock:
        cfg = _cfg(self.tmp, [_row("slow", cmd, rounds="settled")])
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
        with mock.patch("pdca_harness.leaves.run_review") as review, \
             mock.patch("pdca_harness.assemble.assemble_summary") as asm, \
             mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(settle.settle(d, cfg))
            asm.assert_called_once()
            self.assertFalse(settle.settle(d, cfg), "nothing left to settle")
        return review

    def test_green_settled_row_does_not_re_review(self) -> None:
        self._run("true").assert_not_called()

    def test_non_green_settled_row_re_runs_the_reviewer(self) -> None:
        self._run("false").assert_called_once()

    def test_a_finished_round_leaves_no_interrupted_item_in_section_6(self) -> None:
        """eduralph/pdca-harness#1120: the real assembly, not a mock. Pass B used to
        assemble while its own marker still existed, so every finished round wrote the
        INTERRUPTED item into §6 and the C6 guard refused accept."""
        cfg = _cfg(self.tmp, [_row("slow", "true", rounds="settled")])
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
        (d / "check-review.md").write_text("# Review\n\nNo NEEDS-HUMAN items.\n",
                                           encoding="utf-8")
        with mock.patch("pdca_harness.leaves.run_review"), \
             mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(settle.settle(d, cfg))
        self.assertFalse((d / settle.MARKER).exists())
        summary = (d / "SUMMARY.md").read_text(encoding="utf-8")
        self.assertNotIn("INTERRUPTED", summary)
        self.assertNotIn("deferred to the settled round", summary)
        self.assertFalse([it for it in assemble.collect_needs_human(d, cfg)
                          if "INTERRUPTED" in it.text])


class Resume(_Base):
    """An interruption between Pass B's gates and its re-review/assembly (PR #308 review)."""

    def _interrupted(self, cmd: str) -> tuple[Config, Path]:
        cfg = _cfg(self.tmp, [_row("slow", cmd, rounds="settled")])
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
        with mock.patch("pdca_harness.leaves.run_review", side_effect=KeyboardInterrupt), \
             mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(KeyboardInterrupt):
                settle.settle(d, cfg)
        return cfg, d

    def test_marker_survives_and_blocks_accept(self) -> None:
        cfg, d = self._interrupted("false")
        self.assertEqual(settle.pending_ids(d), frozenset())
        self.assertTrue(settle.needs_settle(d))
        items = [it for it in assemble.collect_needs_human(d, cfg) if "INTERRUPTED" in it.text]
        self.assertEqual(len(items), 1)
        self.assertTrue(items[0].no_verdict)

    def test_resume_reviews_and_assembles_without_rerunning_gates(self) -> None:
        cfg, d = self._interrupted(f"touch {self.marker}; false")
        self.marker.unlink()
        with mock.patch("pdca_harness.leaves.run_review") as review, \
             mock.patch("pdca_harness.assemble.assemble_summary") as asm, \
             mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(settle.settle(d, cfg))
        self.assertFalse(self.marker.exists(), "the paid gate must not run again")
        review.assert_called_once()
        asm.assert_called_once()
        self.assertFalse(settle.needs_settle(d))

    def test_resume_skips_a_review_that_already_read_the_settled_record(self) -> None:
        cfg, d = self._interrupted("false")
        import os, time
        (d / "check-review.md").write_text("review", encoding="utf-8")
        later = time.time() + 5
        os.utime(d / "check-review.md", (later, later))
        with mock.patch("pdca_harness.leaves.run_review") as review, \
             mock.patch("pdca_harness.assemble.assemble_summary"), \
             mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), contextlib.redirect_stdout(io.StringIO()):
            settle.settle(d, cfg)
        review.assert_not_called()


class FlowDecision(unittest.TestCase):
    def _decide(self, decisions: list[bool], settled: bool) -> tuple[bool, int, int]:
        with mock.patch.object(flow, "_maybe_auto_iterate", side_effect=decisions) as mai, \
             mock.patch.object(flow.settle, "settle", return_value=settled) as st, \
             mock.patch.object(flow.state, "state", return_value=state.AWAITING_SIGNOFF):
            out = flow._auto_iterate_or_settle(mock.Mock(), Path("x"), by="b", today="t",
                                               apply_now=True)
        return out, mai.call_count, st.call_count

    def test_a_rebuild_never_settles(self) -> None:
        self.assertEqual(self._decide([True], settled=True), (True, 1, 0))

    def test_a_hand_over_settles_then_decides_once_more(self) -> None:
        self.assertEqual(self._decide([False, True], settled=True), (True, 2, 1))
        self.assertEqual(self._decide([False, False], settled=True), (False, 2, 1))

    def test_nothing_to_settle_means_no_second_decision(self) -> None:
        self.assertEqual(self._decide([False], settled=False), (False, 1, 1))


class OnlyWhenAcceptable(unittest.TestCase):
    """Pass B runs the settled rows only on a round that could be accepted as it stands."""

    def setUp(self) -> None:
        import tempfile
        self.d = Path(tempfile.mkdtemp()) / "issue_9"
        self.d.mkdir()
        # As gates records it: the row carries its gating flag (C5-mutants is advisory).
        (self.d / "check-gates.json").write_text(json.dumps({"rows": [
            {"rule_id": "C5-mutants", "result": settle.PENDING, "gating": False}]}),
            encoding="utf-8")

    def tearDown(self) -> None:
        import shutil
        shutil.rmtree(self.d.parent, ignore_errors=True)

    def _decide(self, impl: list[str]) -> int:
        with mock.patch.object(flow, "_maybe_auto_iterate", return_value=False), \
             mock.patch.object(flow.settle, "open_impl", return_value=impl), \
             mock.patch.object(flow.settle, "settle", return_value=False) as st, \
             mock.patch.object(flow.state, "state", return_value=state.AWAITING_SIGNOFF), \
             contextlib.redirect_stderr(io.StringIO()):
            flow._auto_iterate_or_settle(mock.Mock(), self.d, by="b", today="t",
                                         apply_now=True)
        return st.call_count

    def test_a_round_with_impl_work_leaves_the_rows_pending(self) -> None:
        self.assertEqual(self._decide(["T4 batch-review FAILED"]), 0)

    def test_a_round_ready_for_acceptance_runs_them(self) -> None:
        self.assertEqual(self._decide([]), 1)

    def test_a_pending_gating_row_always_runs(self) -> None:
        # wyrd-pdca#363: the shortcut is for advisory rows only. A gating row left pending
        # could reach COMPLETE unrun once its §6 notice is ticked, breaking the invariant
        # that no bundle reaches the human without every gating row having run.
        (self.d / "check-gates.json").write_text(json.dumps({"rows": [
            {"rule_id": "C5-mutants", "result": settle.PENDING, "gating": False},
            {"rule_id": "T9-slow", "result": settle.PENDING, "gating": True}]}),
            encoding="utf-8")
        self.assertEqual(self._decide(["T4 batch-review FAILED"]), 1)
        self.assertEqual(settle.pending_gating_ids(self.d), frozenset({"T9-slow"}))

    def test_an_interrupted_settlement_always_resumes(self) -> None:
        (self.d / settle.MARKER).write_text('{"ids": ["C5-mutants"]}\n', encoding="utf-8")
        self.assertEqual(self._decide(["T4 batch-review FAILED"]), 1)

    def test_open_impl_reads_impl_items_only(self) -> None:
        from pdca_harness import assemble
        items = [assemble.NeedsHumanItem("fix x", assemble.IMPL),
                 assemble.NeedsHumanItem("scope call", assemble.HUMAN)]
        with mock.patch.object(assemble, "collect_needs_human", return_value=items):
            self.assertEqual(settle.open_impl(self.d, mock.Mock()), ["fix x"])
        with mock.patch.object(assemble, "collect_needs_human", side_effect=OSError("x")):
            self.assertEqual(settle.open_impl(self.d, mock.Mock()), [])


class RunIssueSafetyNet(unittest.TestCase):
    def _run(self, defer: bool) -> int:
        cfg = mock.Mock(defer_settled_rows=defer)
        with mock.patch.object(driver.state, "state", return_value=state.AWAITING_SIGNOFF), \
             mock.patch.object(driver.settle, "needs_settle", return_value=True), \
             mock.patch.object(driver.settle, "settle") as st:
            driver.run_issue(Path("x"), cfg)
        return st.call_count

    def test_outside_a_deferring_flow_a_leaked_pending_row_is_settled(self) -> None:
        self.assertEqual(self._run(defer=False), 1)

    def test_a_deferring_flow_leaves_it_to_the_flow(self) -> None:
        self.assertEqual(self._run(defer=True), 0)


if __name__ == "__main__":
    unittest.main()
