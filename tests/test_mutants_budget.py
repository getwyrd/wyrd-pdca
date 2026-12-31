"""scripts/mutants-in-diff: the wall-clock budget and its partial verdict.

A fake `cargo` stands in for cargo-mutants: it prints outcome lines, then hangs, so the
budget (MUTANTS_BUDGET) has to stop it. The verdict must come from what finished.
"""

from __future__ import annotations

import contextlib
import os
import shutil
import signal
import subprocess
import tempfile
import time
import unittest
from pathlib import Path
from unittest import mock

SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "mutants-in-diff"

FAKE = """#!/usr/bin/env bash
echo $$ > "$FAKE_PID"
echo "Found 5 mutants to test"
echo "ok       Unmutated baseline in 1s build + 1s test"
echo "caught   src/a.rs:1:1: replace f -> u8 with 0"
{missed}
echo "unviable src/a.rs:3:1: replace h with ()"
{tail}
"""


def _pid_alive(pid: int) -> bool:
    """Zombie-aware liveness, as in tests/test_progress.py: a killed process adopted by a
    non-reaping init stays a zombie, which a bare ``kill(pid, 0)`` reads as alive."""
    if Path("/proc").is_dir():
        try:
            stat = Path(f"/proc/{pid}/stat").read_text(encoding="ascii", errors="replace")
        except OSError:
            return False
        return stat.rpartition(")")[2].split()[0] not in ("Z", "X")
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    return True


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

    # A hanging fake behaves like cargo-mutants on SIGINT: it stops its own job and exits.
    # Under `timeout --foreground` the budget's SIGINT reaches cargo-mutants alone (#370).
    HANG = 'trap \'kill $! 2>/dev/null; exit 130\' INT; sleep 60 & wait'

    def _install(self, tail: str, *, missed: bool = False) -> None:
        body = FAKE.format(
            missed='echo "MISSED   src/a.rs:2:1: replace g -> bool with true"' if missed else "",
            tail=tail)
        for name in ("cargo", "cargo-mutants"):
            p = self.tmp / "bin" / name
            p.write_text(body, encoding="utf-8")
            p.chmod(0o755)

    def _env(self, budget: str = "2") -> dict:
        return {**os.environ, "PATH": f"{self.tmp / 'bin'}:{os.environ['PATH']}",
                "PDCA_BUNDLE": str(self.tmp / "bundle"), "PDCA_WORKTREE": str(self.tmp / "repo"),
                "MUTANTS_BUDGET": budget, "FAKE_PID": str(self.tmp / "fake.pid")}

    def _run(self, *, missed: bool, hang: bool, rc: int = 0) -> subprocess.CompletedProcess:
        self._install(self.HANG if hang else f"exit {rc}", missed=missed)
        return subprocess.run(["bash", str(SCRIPT)], env=self._env(), capture_output=True,
                              text=True, timeout=240)

    def test_an_early_kill_is_not_a_partial_pass(self) -> None:
        # #369: exit 137 also means "killed" (the scope's MemoryMax), not only "budget
        # reached". Killed long before the budget, the run must fail, not pass as PARTIAL.
        self._install("kill -KILL $$")
        r = subprocess.run(["bash", str(SCRIPT)], env=self._env("100"), capture_output=True,
                           text=True, timeout=240)
        self.assertNotEqual(r.returncode, 0, r.stdout + r.stderr)
        self.assertNotIn("PARTIAL", r.stdout)

    def test_a_kill_just_before_the_budget_is_not_a_partial_pass(self) -> None:
        # #369 review: $SECONDS counts whole seconds, so a kill ~0.7 s into a 1 s budget can
        # read as 1 s elapsed. Only MORE than the budget makes a 137 the deadline.
        self._install("sleep 0.7; kill -KILL $$")
        for _ in range(3):
            r = subprocess.run(["bash", str(SCRIPT)], env=self._env("1"), capture_output=True,
                               text=True, timeout=240)
            self.assertNotEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertNotIn("PARTIAL", r.stdout)

    def test_the_leftover_cleanup_is_not_counted_against_the_budget(self) -> None:
        # #369 again: a kill before the budget must not read as the deadline because the
        # cleanup after it (#371) was slow. The cleanup's /proc search is slowed past the budget.
        self._install("kill -KILL $$")
        grep = self.tmp / "bin" / "grep"
        grep.write_text("#!/usr/bin/env bash\n"
                        'case "$*" in *PDCA_MUTANTS_RUN*) sleep 3 ;; esac\n'
                        f'exec {shutil.which("grep")} "$@"\n', encoding="utf-8")
        grep.chmod(0o755)
        r = subprocess.run(["bash", str(SCRIPT)], env=self._env("2"), capture_output=True,
                           text=True, timeout=240)
        self.assertEqual(r.returncode, 137, r.stdout + r.stderr)
        self.assertNotIn("PARTIAL", r.stdout)

    def test_the_driver_cleanup_reaches_the_mutation_run(self) -> None:
        # #370: the driver starts a gate in its own session and kills that process group on
        # cancel or timeout_secs (progress.py). A non-foreground `timeout` moved itself and
        # cargo into a new group, out of the driver's reach.
        self._install(self.HANG)
        proc = subprocess.Popen(["bash", str(SCRIPT)], env=self._env("100"),
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                                start_new_session=True)
        pid_file = self.tmp / "fake.pid"
        group = None  # the fake's process group: proc's own, unless the run escaped it
        try:
            for _ in range(200):
                if pid_file.is_file() and pid_file.read_text().strip():
                    break
                time.sleep(0.05)
            fake = int(pid_file.read_text())
            group = os.getpgid(fake)
            os.killpg(proc.pid, signal.SIGKILL)
            proc.wait(timeout=10)
            for _ in range(100):
                if not _pid_alive(fake):
                    break
                time.sleep(0.05)
            else:
                self.fail("the mutation run survived the driver's process-group kill")
        finally:
            if proc.poll() is None:
                proc.kill()
            # A failing run escaped into timeout's group: take timeout and the fake's children
            # with it, not the fake shell alone (#372).
            if group is not None and group != os.getpgrp():
                with contextlib.suppress(ProcessLookupError):
                    os.killpg(group, signal.SIGKILL)

    @unittest.skipUnless(Path("/proc/self/environ").exists(), "needs Linux /proc")
    def test_a_failing_cleanup_test_leaves_no_process_behind(self) -> None:
        # #372: put the #370 regression back (no --foreground), let the test above fail, and
        # look for anything of that run that is still alive.
        regressed = self.tmp / "mutants-in-diff"
        regressed.write_text(SCRIPT.read_text(encoding="utf-8").replace(
            "timeout --foreground ", "timeout "), encoding="utf-8")
        inner = Budget("test_the_driver_cleanup_reaches_the_mutation_run")
        result = unittest.TestResult()
        with mock.patch(f"{__name__}.SCRIPT", regressed):
            inner.run(result)
        self.assertEqual(len(result.failures), 1, result.errors)
        marker = f"FAKE_PID={inner.tmp / 'fake.pid'}".encode()

        def survivors() -> list[int]:
            found = []
            for env in Path("/proc").glob("[0-9]*/environ"):
                with contextlib.suppress(OSError):
                    if marker in env.read_bytes().split(b"\0") and _pid_alive(int(env.parent.name)):
                        found.append(int(env.parent.name))
            return found

        for _ in range(100):
            if not survivors():
                break
            time.sleep(0.05)
        left = survivors()
        for pid in left:
            with contextlib.suppress(ProcessLookupError):
                os.kill(pid, signal.SIGKILL)
        self.assertEqual(left, [])

    def test_budget_expiry_stops_what_cargo_mutants_left_behind(self) -> None:
        # #371: a child cargo-mutants is blocked on never sees the foreground timeout's signal.
        # It ignores SIGINT here, holds stdout, and sits in a session of its own for good measure.
        child_file = self.tmp / "child.pid"
        self._install(f"setsid bash -c 'echo $$ > {child_file}; trap \"\" INT; exec sleep 40' &\n"
                      "sleep 1; trap 'exit 130' INT; sleep 60 & wait")
        started = time.monotonic()
        try:
            r = subprocess.run(["bash", str(SCRIPT)], env=self._env(), capture_output=True,
                               text=True, timeout=240)
            self.assertLess(time.monotonic() - started, 30, "the leftover child kept tee open")
            self.assertEqual(r.returncode, 0, r.stdout + r.stderr)
            self.assertIn("PARTIAL", r.stdout)
            self.assertFalse(_pid_alive(int(child_file.read_text())), r.stderr)
        finally:
            if child_file.is_file():
                with contextlib.suppress(ProcessLookupError, ValueError):
                    os.kill(int(child_file.read_text()), signal.SIGKILL)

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
        self._install("exit 0")
        r = subprocess.run(["bash", str(SCRIPT)], env=self._env("30m"), capture_output=True,
                           text=True)
        self.assertNotEqual(r.returncode, 0)
        self.assertIn("'30m' is not a positive integer", r.stderr)


if __name__ == "__main__":
    unittest.main()
