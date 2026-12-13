"""scripts/mutants-in-diff: the wall-clock budget and its partial verdict.

A fake `cargo` stands in for cargo-mutants: it prints outcome lines, then hangs, so the
budget (MUTANTS_BUDGET) has to stop it. The verdict must come from what finished.
"""

from __future__ import annotations

import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "mutants-in-diff"

FAKE = """#!/usr/bin/env bash
echo "Found 5 mutants to test"
echo "ok       Unmutated baseline in 1s build + 1s test"
echo "caught   src/a.rs:1:1: replace f -> u8 with 0"
{missed}
echo "unviable src/a.rs:3:1: replace h with ()"
{tail}
"""


@unittest.skipUnless(shutil.which("timeout") and shutil.which("bash"), "needs coreutils timeout")
class Budget(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp())
        (self.tmp / "repo").mkdir()
        (self.tmp / "repo" / "Cargo.toml").write_text("[workspace]\n", encoding="utf-8")
        (self.tmp / "bundle").mkdir()
        (self.tmp / "bundle" / "patch.diff").write_text("", encoding="utf-8")
        (self.tmp / "bin").mkdir()

    def tearDown(self) -> None:
        shutil.rmtree(self.tmp, ignore_errors=True)

    def _run(self, *, missed: bool, hang: bool, rc: int = 0) -> subprocess.CompletedProcess:
        body = FAKE.format(
            missed='echo "MISSED   src/a.rs:2:1: replace g -> bool with true"' if missed else "",
            tail="sleep 60" if hang else f"exit {rc}")
        for name in ("cargo", "cargo-mutants"):
            p = self.tmp / "bin" / name
            p.write_text(body, encoding="utf-8")
            p.chmod(0o755)
        env = {**os.environ, "PATH": f"{self.tmp / 'bin'}:{os.environ['PATH']}",
               "PDCA_BUNDLE": str(self.tmp / "bundle"), "PDCA_WORKTREE": str(self.tmp / "repo"),
               "MUTANTS_BUDGET": "2"}
        return subprocess.run(["bash", str(SCRIPT)], env=env, capture_output=True, text=True,
                              timeout=240)

    def test_a_capped_run_with_no_survivors_passes_marked_partial(self) -> None:
        r = self._run(missed=False, hang=True)
        self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertIn("PARTIAL", r.stdout)
        self.assertIn("2 of 5 mutants reported, 0 missed", r.stdout)

    def test_a_capped_run_with_a_survivor_fails(self) -> None:
        r = self._run(missed=True, hang=True)
        self.assertEqual(r.returncode, 2, r.stdout + r.stderr)
        self.assertIn("3 of 5 mutants reported, 1 missed", r.stdout)

    def test_a_run_inside_the_budget_keeps_cargo_mutants_verdict(self) -> None:
        r = self._run(missed=True, hang=False, rc=2)
        self.assertEqual(r.returncode, 2)
        self.assertNotIn("PARTIAL", r.stdout)
        self.assertEqual(self._run(missed=False, hang=False).returncode, 0)

    def test_a_bad_budget_is_refused(self) -> None:
        self._run(missed=False, hang=False)              # installs the fakes on PATH
        env = {**os.environ, "PATH": f"{self.tmp / 'bin'}:{os.environ['PATH']}",
               "PDCA_BUNDLE": str(self.tmp / "bundle"),
               "PDCA_WORKTREE": str(self.tmp / "repo"), "MUTANTS_BUDGET": "30m"}
        r = subprocess.run(["bash", str(SCRIPT)], env=env, capture_output=True, text=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("'30m' is not a positive integer", r.stderr)


if __name__ == "__main__":
    unittest.main()
