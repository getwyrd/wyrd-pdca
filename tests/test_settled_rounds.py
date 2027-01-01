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

import argparse
import contextlib
import errno
import io
import json
import shutil
import tempfile
import threading
import unittest
from pathlib import Path
from unittest import mock

from pdca_harness import (assemble, cleanup, cli, driver, finding_triage, flow, gates, leaves,
                          settle, signoff,
                          state)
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


class _Pending(unittest.TestCase):
    """A bundle with one pending advisory row."""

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


class OnlyWhenAcceptable(_Pending):
    """Pass B runs the settled rows only on a round that could be accepted as it stands."""

    def _decide(self, impl: list[str]) -> int:
        with mock.patch.object(flow, "_maybe_auto_iterate", return_value=False), \
             mock.patch.object(flow.settle, "open_impl", return_value=impl), \
             mock.patch.object(flow.settle, "settle", return_value=False) as st, \
             mock.patch.object(flow.state, "state", return_value=state.AWAITING_SIGNOFF), \
             contextlib.redirect_stderr(io.StringIO()):
            flow._auto_iterate_or_settle(mock.Mock(process_dir=self.d.parent), self.d, by="b", today="t",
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


class SignOffDuringPassB(_Base):
    """wyrd-pdca#335: nothing a human records while Pass B runs is lost."""

    def _pass_a(self) -> tuple[Config, Path]:
        cfg = _cfg(self.tmp, [_row("slow", "true", rounds="settled")])
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        (d / "check-review.md").write_text("# Review\n\n- NEEDS-HUMAN — pick a name\n",
                                           encoding="utf-8")
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
            assemble.assemble_summary(d, cfg)
        return cfg, d

    def _settle(self, cfg: Config, d: Path, human) -> None:
        real = gates.run_settled

        def meanwhile(*a, **kw):
            human(d / "SUMMARY.md")
            return real(*a, **kw)

        with mock.patch.object(gates, "run_settled", side_effect=meanwhile), \
             mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(settle.settle(d, cfg))

    def test_a_tick_made_during_pass_b_is_kept(self) -> None:
        cfg, d = self._pass_a()

        def tick(summary: Path) -> None:
            text = summary.read_text(encoding="utf-8").replace("- [ ] ", "- [x] ")
            text = text.replace("## 7.", "- [x] a row the human added\n\n## 7.")
            summary.write_text(text, encoding="utf-8")

        self._settle(cfg, d, tick)
        summary = d / "SUMMARY.md"
        ticked = " | ".join(signoff.cleared_needs_human(summary))
        self.assertIn("pick a name", ticked)
        self.assertIn("a row the human added", ticked)
        self.assertNotIn("NEVER RAN", ticked)
        self.assertEqual(signoff.open_needs_human(summary), [])
        self.assertFalse((d / settle.MARKER).exists())

    def test_a_sign_off_made_during_pass_b_is_not_written_over(self) -> None:
        cfg, d = self._pass_a()
        self._settle(cfg, d, lambda s: signoff.record(s, action="iterate-do", by="h",
                                                      date="d", delta="my reason"))
        self.assertIn("my reason", (d / "SUMMARY.md").read_text(encoding="utf-8"))
        self.assertTrue((d / settle.MARKER).exists())

    def test_a_tick_during_the_triage_call_does_not_finish_on_a_stale_record(self) -> None:
        for ticks, calls, finished in ((1, 2, True), (9, 2, False)):
            shutil.rmtree(self.tmp / "results", ignore_errors=True)
            cfg, d = self._pass_a()
            cfg.finding_triage_mode = "api"
            (cfg.root / "docs").mkdir(exist_ok=True)
            (cfg.root / finding_triage.RUBRIC).write_text("# rubric\n", encoding="utf-8")
            asked = []

            def ask(_cfg, _request):
                asked.append(1)
                if len(asked) <= ticks:          # the human edits SUMMARY meanwhile
                    with (d / "SUMMARY.md").open("a", encoding="utf-8") as fh:
                        fh.write("\n")
                return {"findings": [], "criterion_met": True, "notes": ""}

            with mock.patch.object(finding_triage, "_ask_model", side_effect=ask), \
                 mock.patch("pdca_harness.driver._size_backstop"), \
                 contextlib.redirect_stderr(io.StringIO()), \
                 contextlib.redirect_stdout(io.StringIO()):
                settle.settle(d, cfg)
            self.assertEqual(len(asked), calls, ticks)
            self.assertEqual(not (d / settle.MARKER).exists(), finished, ticks)

    def test_a_tick_is_not_carried_to_a_row_differing_only_by_case(self) -> None:
        summary = self.tmp / "SUMMARY.md"
        summary.write_text("## 6. NEEDS-HUMAN\n- [x] bad bound in src/A.rs:1\n",
                           encoding="utf-8")
        block = assemble._keep_ticks(summary, "- [ ] bad bound in src/a.rs:1")
        self.assertIn("- [ ] bad bound in src/a.rs:1", block)
        self.assertIn("- [x] bad bound in src/A.rs:1", block)

    def test_an_accept_under_way_when_pass_b_starts_is_not_overtaken(self) -> None:
        cfg, d = self._pass_a()
        summary = d / "SUMMARY.md"
        summary.write_text(summary.read_text(encoding="utf-8").replace("- [ ]", "- [x]"),
                           encoding="utf-8")
        ran: list[bool] = []
        with mock.patch.object(gates, "run_settled") as run, \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            other = threading.Thread(target=lambda: ran.append(settle.settle(d, cfg)))
            with settle.guard(d, cfg):       # an accept: C6 read … write
                self.assertEqual(flow.accept_blockers(d, cfg), [])
                other.start()
                other.join(0.3)
                self.assertFalse((d / settle.MARKER).exists())
                signoff.record(summary, action="accept", by="h", date="d")
            other.join(5)
        self.assertEqual(ran, [False])
        run.assert_not_called()
        self.assertFalse((d / settle.MARKER).exists())

    def test_no_accept_while_a_gating_row_is_unrun(self) -> None:
        cfg = _cfg(self.tmp, [_row("must", "true", rounds="settled", gating=True)])
        cfg.defer_settled_rows = True
        d = self._bundle(cfg)
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
        (d / "SUMMARY.md").write_text("## 6. NEEDS-HUMAN\n- [x] must NEVER RAN\n",
                                      encoding="utf-8")
        with contextlib.redirect_stderr(io.StringIO()):
            blockers = flow.accept_blockers(d, cfg)
        self.assertTrue(any("must" in b for b in blockers), blockers)

    def test_two_runs_never_settle_the_same_round_at_once(self) -> None:
        cfg, d = self._pass_a()
        real, running, release = gates.run_settled, threading.Event(), threading.Event()
        runs: list[int] = []

        def slow(*a, **kw):
            runs.append(1)
            running.set()
            release.wait(5)
            return real(*a, **kw)

        with mock.patch.object(gates, "run_settled", side_effect=slow), \
             mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            first = threading.Thread(target=settle.settle, args=(d, cfg))
            second = threading.Thread(target=settle.settle, args=(d, cfg))
            first.start()
            self.assertTrue(running.wait(5))
            second.start()
            second.join(0.3)
            waited = second.is_alive()
            release.set()
            first.join(5)
            second.join(5)
        self.assertTrue(waited)
        self.assertEqual(len(runs), 1)

    def test_a_placeholder_outcome_is_no_sign_off(self) -> None:
        cfg, d = self._pass_a()
        summary = d / "SUMMARY.md"
        summary.write_text(summary.read_text(encoding="utf-8").replace(
            "- Outcome:\n- Iteration", "- Outcome: (pending)\n- Iteration"), encoding="utf-8")
        with mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            self.assertTrue(settle.settle(d, cfg))
        self.assertEqual(settle.pending_ids(d), frozenset())

    def test_no_accept_while_the_settlement_is_unfinished(self) -> None:
        cfg, d = self._pass_a()
        summary = d / "SUMMARY.md"
        summary.write_text(summary.read_text(encoding="utf-8").replace("- [ ]", "- [x]"),
                           encoding="utf-8")
        self.assertEqual(flow.accept_blockers(d, cfg), [])
        (d / settle.MARKER).write_text('{"ids": ["slow"]}\n', encoding="utf-8")
        with contextlib.redirect_stderr(io.StringIO()):
            self.assertTrue(flow.accept_blockers(d, cfg))


class NothingMovesUnderPassB(_Base):
    """wyrd-pdca#335: while Pass B runs, no other command archives or rewrites the attempt."""

    def _pass_a(self) -> tuple[Config, Path]:
        cfg = _cfg(self.tmp, [_row("slow", "true", rounds="settled")])
        cfg.defer_settled_rows = True
        cfg.auto_iterate = True
        d = self._bundle(cfg)
        (d / "check-review.md").write_text("# Review\n\n- NEEDS-HUMAN — pick a name\n",
                                           encoding="utf-8")
        with contextlib.redirect_stderr(io.StringIO()):
            gates.run_gates(d, cfg)
            assemble.assemble_summary(d, cfg)
        return cfg, d

    def _during_pass_b(self, cfg: Config, d: Path, act) -> None:
        """Run ``act`` while Pass B, in another thread, is inside its gate rows."""
        real, running, release = gates.run_settled, threading.Event(), threading.Event()

        def slow(*a, **kw):
            running.set()
            release.wait(10)
            return real(*a, **kw)

        with mock.patch.object(gates, "run_settled", side_effect=slow), \
             mock.patch("pdca_harness.driver._size_backstop"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            pass_b = threading.Thread(target=settle.settle, args=(d, cfg))
            pass_b.start()
            try:
                self.assertTrue(running.wait(5))
                act()
            finally:
                release.set()
                pass_b.join(10)

    def _files(self, d: Path) -> dict[str, bytes]:
        return {p.name: p.read_bytes() for p in d.iterdir() if p.is_file()}

    def test_every_attempt_changing_command_is_refused(self) -> None:
        cfg, d = self._pass_a()

        def act() -> None:
            before = self._files(d)
            for flag in ("accept", "iterate_do", "iterate_plan", "discontinue"):
                args = argparse.Namespace(issue_id="7", by="h", delta="", accept=False,
                                          iterate_do=False, iterate_plan=False,
                                          discontinue=False)
                setattr(args, flag, True)
                self.assertEqual(cli._signoff(cfg, args), 1, flag)
            self.assertEqual(cli._gates(cfg, argparse.Namespace(working_tree=False,
                                                                issue_id="7")), 1)
            self.assertEqual(cli._split(cfg, argparse.Namespace(issue_id="7", accept=True,
                                                                ids=None)), 1)
            self.assertFalse(cleanup._discontinue(cfg, d, {}, by="h", today="d"))
            with self.assertRaises(settle.SettlementRunning):
                driver.advance(d, cfg)
            (d / "signoff-decision").write_text("iterate-plan\nno\n", encoding="utf-8")
            self.assertEqual(flow._apply_decision(cfg, d, by="h", today="d", apply_now=True),
                             flow.BUSY)
            self.assertFalse(flow._maybe_auto_iterate(cfg, d, by="h", today="d",
                                                      apply_now=True))
            (d / "signoff-decision").unlink()
            self.assertEqual(self._files(d), before)

        self._during_pass_b(cfg, d, act)
        self.assertEqual(state.iteration_archives(d), [])

    def test_the_first_accept_check_writes_nothing_under_pass_b(self) -> None:
        cfg, d = self._pass_a()
        (d / "deferred-findings.json").write_text("not json", encoding="utf-8")

        def act() -> None:
            before = (d / "SUMMARY.md").read_bytes()
            (d / "signoff-decision").write_text("accept\n", encoding="utf-8")
            self.assertEqual(flow._apply_decision(cfg, d, by="h", today="d", apply_now=True),
                             "busy")
            self.assertEqual((d / "SUMMARY.md").read_bytes(), before)
            (d / "signoff-decision").unlink()

        self._during_pass_b(cfg, d, act)

    def test_a_busy_bundle_gets_no_sign_off_session(self) -> None:
        cfg, d = self._pass_a()
        cfg.auto_iterate = False

        def act() -> None:
            for decision in ("", "accept\n"):
                if decision:
                    (d / "signoff-decision").write_text(decision, encoding="utf-8")
                before = self._files(d)
                with mock.patch.object(leaves, "run_signoff") as one, \
                     mock.patch.object(leaves, "run_signoff_batch") as batch, \
                     mock.patch.object(flow, "_build_all") as build:
                    self.assertEqual(
                        flow._signoff_and_apply(cfg, d, by="h", today="d"), "busy")
                    used = flow._drive_wave(cfg, [d], by="h", today="d", max_passes=5)
                one.assert_not_called()
                batch.assert_not_called()
                self.assertEqual((used, build.call_count), (1, 1))
                self.assertEqual(self._files(d), before)

        self._during_pass_b(cfg, d, act)

    def _locked_elsewhere(self, cfg: Config, d: Path) -> bool:
        """Is the bundle's guard refused to another thread (as to another process)?"""
        refused: list[bool] = []

        def attempt() -> None:
            try:
                with settle.guard(d, cfg):
                    refused.append(False)
            except settle.SettlementRunning:
                refused.append(True)

        other = threading.Thread(target=attempt)
        other.start()
        other.join(5)
        return refused == [True]

    def test_the_guard_spans_the_sign_off_session(self) -> None:
        cfg, d = self._pass_a()
        cfg.auto_iterate = False
        during: list[bool] = []

        def session(*_) -> None:
            during.append(self._locked_elsewhere(cfg, d))

        with mock.patch.object(leaves, "run_signoff", side_effect=session), \
             mock.patch.object(leaves, "run_signoff_batch", side_effect=session), \
             mock.patch.object(flow, "_build_all"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            flow._signoff_and_apply(cfg, d, by="h", today="d")
            flow._drive_wave(cfg, [d], by="h", today="d", max_passes=1)
        self.assertEqual(during, [True, True])
        self.assertFalse(self._locked_elsewhere(cfg, d))   # and let go afterwards

    def test_a_wave_resumes_a_settlement_with_auto_iterate_off(self) -> None:  # #410
        cfg, d = self._pass_a()
        cfg.auto_iterate = False
        (d / settle.MARKER).write_text('{"ids": ["slow"]}\n', encoding="utf-8")
        order: list[str] = []

        def resume(bundle, _cfg) -> bool:
            order.append("settle")
            (bundle / settle.MARKER).unlink()
            return True

        with mock.patch.object(flow.settle, "settle", side_effect=resume), \
             mock.patch.object(leaves, "run_signoff_batch",
                               side_effect=lambda *_: order.append("session")), \
             mock.patch.object(flow, "_build_all"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            flow._drive_wave(cfg, [d], by="h", today="d", max_passes=1)
        self.assertEqual(order, ["settle", "session"])

    def test_two_paths_to_one_bundle_share_the_guard(self) -> None:
        cfg, d = self._pass_a()
        link = d.parent / "issue_LINKED"
        link.symlink_to(d, target_is_directory=True)
        with settle.guard(d, cfg):
            self.assertTrue(self._locked_elsewhere(cfg, link))

    def test_a_bundle_moved_on_since_it_was_queued_gets_no_session(self) -> None:
        cfg, d = self._pass_a()
        cfg.auto_iterate = False
        real = flow._hold_for_signoff

        def signed_off_first(held, cfg, d):
            signoff.record(d / "SUMMARY.md", action="discontinue", by="other", date="d")
            return real(held, cfg, d)

        with mock.patch.object(flow, "_hold_for_signoff", side_effect=signed_off_first), \
             mock.patch.object(leaves, "run_signoff") as one, \
             mock.patch.object(leaves, "run_signoff_batch") as batch, \
             mock.patch.object(flow, "_build_all"), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            flow._drive_wave(cfg, [d], by="h", today="d", max_passes=2)
        one.assert_not_called()
        batch.assert_not_called()

    def test_routing_leaves_a_held_bundle_instead_of_waiting_on_it(self) -> None:
        cfg, d = self._pass_a()
        holding, release = threading.Event(), threading.Event()

        def hold() -> None:
            with settle.guard(d, cfg):
                holding.set()
                release.wait(10)

        other = threading.Thread(target=hold)
        other.start()
        try:
            self.assertTrue(holding.wait(5))
            with mock.patch.object(settle, "settle") as pass_b, \
                 contextlib.redirect_stderr(io.StringIO()):
                self.assertFalse(flow._auto_iterate_or_settle(cfg, d, by="h", today="d",
                                                              apply_now=False))
            pass_b.assert_not_called()
        finally:
            release.set()
            other.join(10)

    def test_a_crashed_pass_b_can_still_be_iterated(self) -> None:
        cfg, d = self._pass_a()
        with mock.patch.object(gates, "run_settled", side_effect=KeyboardInterrupt), \
             contextlib.redirect_stderr(io.StringIO()), \
             contextlib.redirect_stdout(io.StringIO()):
            with self.assertRaises(KeyboardInterrupt):
                settle.settle(d, cfg)
        self.assertTrue((d / settle.MARKER).exists())
        with settle.guard(d, cfg):                       # the guard went with the run
            signoff.record(d / "SUMMARY.md", action="iterate-plan", by="h", date="d")
            with contextlib.redirect_stderr(io.StringIO()), \
                 contextlib.redirect_stdout(io.StringIO()):
                driver.advance(d, cfg)
        self.assertFalse((d / settle.MARKER).exists())
        self.assertEqual(len(state.iteration_archives(d)), 1)


class ResumeBeforeDeciding(_Pending):
    """wyrd-pdca#346, #354: an unfinished settlement is completed before any decision."""

    def test_the_marker_is_settled_before_the_first_decision(self) -> None:
        (self.d / settle.MARKER).write_text('{"ids": ["C5-mutants"]}\n', encoding="utf-8")
        order: list[str] = []

        def run(d, cfg):
            order.append("settle")
            (d / settle.MARKER).unlink()
            return True

        with mock.patch.object(flow, "_maybe_auto_iterate",
                               side_effect=lambda *a, **k: order.append("decide") or False), \
             mock.patch.object(flow.settle, "settle", side_effect=run), \
             mock.patch.object(flow.state, "state", return_value=state.AWAITING_SIGNOFF):
            flow._auto_iterate_or_settle(mock.Mock(process_dir=self.d.parent), self.d, by="b", today="t",
                                         apply_now=True)
        self.assertEqual(order, ["settle", "decide"])


class ClearedFindings(unittest.TestCase):
    """wyrd-pdca#360, #362, #364: what decides whether Pass B is worth running."""

    def setUp(self) -> None:
        self.d = Path(tempfile.mkdtemp())

    def tearDown(self) -> None:
        shutil.rmtree(self.d, ignore_errors=True)

    def _open(self, section: str, record: dict | None = None,
              items: tuple[str, ...] = ("fix the parser", "fix the retry loop")) -> list[str]:
        (self.d / "SUMMARY.md").write_text(f"## 6. NEEDS-HUMAN\n{section}", encoding="utf-8")
        found = [assemble.NeedsHumanItem(t, assemble.IMPL) for t in items]
        with mock.patch.object(assemble, "collect_needs_human", return_value=found), \
             mock.patch.object(finding_triage, "live_record", return_value=record):
            return settle.open_impl(self.d, mock.Mock())

    def test_ticked_impl_items_are_cleared(self) -> None:
        self.assertEqual(self._open("- [x] fix the parser\n- [ ] fix the retry loop\n"),
                         ["fix the retry loop"])
        self.assertEqual(self._open("- [x] fix the parser\n- [x] fix the retry loop\n"), [])

    def test_the_live_triage_decides_what_is_implementation_work(self) -> None:
        finding = {"summary": "the test gap", "path_line": "a.rs:3"}
        record = {"routing": {"rebuild_for": [finding], "ai_decided": [], "gating_red": []}}
        self.assertEqual(self._open("- [ ] untagged gap\n", record, items=()),
                         ["the test gap"])
        none = {"routing": {"rebuild_for": [], "ai_decided": [], "gating_red": []}}
        self.assertEqual(self._open("- [ ] fix the parser\n", none), [])
        self.assertEqual(self._open("- [x] gap at a.rs:3\n- [ ] other\n", record), [])

    def test_only_a_complete_location_or_gate_name_is_cleared(self) -> None:
        record = {"routing": {"rebuild_for": [{"summary": "the test gap", "path_line": "a.rs:3"}],
                              "ai_decided": [], "gating_red": ["lint"]}}
        both = ["the test gap", "lint"]
        for tick in ("gap at a.rs:30", "gap at x/a.rs:3", "gap at A.rs:3",
                     "lint-extra FAILED (gating) — x", "the test gap at b.rs:9"):
            self.assertEqual(self._open(f"- [x] {tick}\n- [ ] other\n", record), both, tick)
        # An open row at the same place wins over a ticked one.
        self.assertEqual(self._open("- [x] gap at a.rs:3\n- [ ] no test for `a.rs:3`\n"
                                    "- [x] lint FAILED (gating) — x\n", record),
                         ["the test gap"])


class ClearedByText(ClearedFindings):
    def test_a_bare_text_tick_does_not_outweigh_an_open_location(self) -> None:  # #414
        record = {"routing": {"rebuild_for": [{"summary": "missing test", "path_line": "a.rs:3"}],
                              "ai_decided": [], "gating_red": []}}
        self.assertEqual(self._open("- [x] missing test\n- [ ] no test for a.rs:3\n", record),
                         ["missing test"])
        self.assertEqual(self._open("- [x] missing test\n- [ ] other\n", record), [])

    def test_a_tick_naming_only_the_gate_does_not_clear_it(self) -> None:  # #415
        record = {"routing": {"rebuild_for": [], "ai_decided": [], "gating_red": ["lint"]}}
        for rest in ("- [ ] lint FAILED (gating) — x\n", "- [ ] other\n"):
            self.assertEqual(self._open("- [x] lint\n" + rest, record), ["lint"], rest)


class WindowsLock(unittest.TestCase):
    """wyrd-pdca#413: only contention is retried."""

    def _lock(self, errors: list[int], *, wait: bool) -> int:
        from pdca_harness import drive_claim
        msvcrt = mock.Mock(LK_LOCK=1, LK_NBLCK=2)
        msvcrt.locking.side_effect = [OSError(e, "x") for e in errors] + [None]
        with tempfile.TemporaryFile() as fh, \
                mock.patch.object(drive_claim, "_CONTENDED", {errno.EACCES}):
            settle._lock_windows(msvcrt, fh.fileno(), wait=wait)
        return msvcrt.locking.call_count

    def test_contention_is_retried_and_other_errors_are_raised(self) -> None:
        self.assertEqual(self._lock([errno.EACCES], wait=True), 2)
        with self.assertRaises(BlockingIOError):
            self._lock([errno.EACCES], wait=False)
        for wait in (True, False):
            with self.assertRaises(OSError) as caught:
                self._lock([errno.EINVAL], wait=wait)
            self.assertEqual(caught.exception.errno, errno.EINVAL)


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
