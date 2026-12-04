"""Concurrent Check leaves (getwyrd/wyrd-pdca#309, stdlib unittest).

  (a) [driver].check_leaf_concurrency parses strictly: a bad value falls back to 1;
  (b) at 1 the reviewer and advisory leaves run one after another, reviewer first;
  (c) above 1 they overlap (a barrier only the concurrent path can pass);
  (d) a leaf that raises cancels its running siblings: each kills its own process
      group and unwinds with progress.Cancelled; the original exception propagates;
  (e) the rubric snapshot is taken once, before any leaf starts.

Run from the project root: PYTHONPATH=src python -m unittest discover -s tests
"""

from __future__ import annotations

import contextlib
import io
import os
import threading
import time
import unittest
from pathlib import Path
from unittest import mock

from pdca_harness import leaves, progress


def _cfg(width: int) -> mock.Mock:
    return mock.Mock(check_leaf_concurrency=width)


def _run(width: int, jobs: list) -> None:
    review, *adv = jobs
    with mock.patch.object(leaves, "run_review", side_effect=lambda d, cfg: review()), \
         mock.patch.object(leaves, "_advisory_jobs",
                           return_value=[(f"a{i}", j) for i, j in enumerate(adv)]), \
         mock.patch.object(leaves.rubric_mod, "load") as load, \
         contextlib.redirect_stderr(io.StringIO()):
        leaves.run_check_leaves(Path("issue_1"), _cfg(width))
    return load


class Parsing(unittest.TestCase):
    def _load(self, value) -> int:
        from pdca_harness import config
        import tempfile, shutil
        tmp = Path(tempfile.mkdtemp())
        try:
            (tmp / "pdca.toml").write_text(
                f"[driver]\ncheck_leaf_concurrency = {value}\n", encoding="utf-8")
            with contextlib.redirect_stderr(io.StringIO()):
                return config.Config.load(tmp).check_leaf_concurrency
        finally:
            shutil.rmtree(tmp, ignore_errors=True)

    def test_values(self) -> None:
        self.assertEqual(self._load(0), 0)
        self.assertEqual(self._load(3), 3)
        self.assertEqual(self._load(-1), 1)
        self.assertEqual(self._load('"many"'), 1)


class Ordering(unittest.TestCase):
    def test_sequential_by_default_reviewer_first(self) -> None:
        seen: list[str] = []
        load = _run(1, [lambda: seen.append("reviewer"),
                        lambda: seen.append("a0"), lambda: seen.append("a1")])
        self.assertEqual(seen, ["reviewer", "a0", "a1"])
        load.assert_not_called()  # the sequential path is untouched

    def test_concurrent_leaves_overlap(self) -> None:
        barrier = threading.Barrier(3, timeout=5)
        load = _run(0, [barrier.wait, barrier.wait, barrier.wait])  # deadlocks if serial
        load.assert_called_once()

    def test_width_caps_the_overlap(self) -> None:
        live, peak, lock = [0], [0], threading.Lock()

        def job() -> None:
            with lock:
                live[0] += 1
                peak[0] = max(peak[0], live[0])
            time.sleep(0.2)
            with lock:
                live[0] -= 1
        _run(2, [job, job, job, job])
        self.assertEqual(peak[0], 2)


class Cancellation(unittest.TestCase):
    def test_a_raising_leaf_cancels_running_siblings(self) -> None:
        pidfile = Path(os.environ.get("TMPDIR", "/tmp")) / f"pdca-cancel-{os.getpid()}"
        outcome: list[str] = []

        def sleeper() -> None:
            try:
                progress.run_with_heartbeat(
                    f"echo $$ > {pidfile}; exec sleep 60", shell=True, capture=True,
                    interval=15)
                outcome.append("finished")
            except progress.Cancelled:
                outcome.append("cancelled")
                raise

        def boom() -> None:
            deadline = time.monotonic() + 5
            while not pidfile.exists() and time.monotonic() < deadline:
                time.sleep(0.05)
            raise RuntimeError("leaf blew up")

        t0 = time.monotonic()
        with self.assertRaisesRegex(RuntimeError, "leaf blew up"):
            _run(0, [sleeper, boom])
        self.assertLess(time.monotonic() - t0, 15, "siblings must not run to completion")
        self.assertEqual(outcome, ["cancelled"])
        pid = int(pidfile.read_text().strip())
        pidfile.unlink()
        with self.assertRaises(ProcessLookupError):
            os.kill(pid, 0)  # the cancelled leaf's process group was killed

    def test_cancel_scope_outside_threads_is_inert(self) -> None:
        rc, out, _ = progress.run_with_heartbeat("echo hi", shell=True, capture=True)
        self.assertEqual((rc, out.strip()), (0, "hi"))


if __name__ == "__main__":
    unittest.main()


class MemoryBudget(unittest.TestCase):
    def _cfg(self, width: int, lanes: int = 2, reviewer: str = "16G", adv=("8G", "8G", "4G")):
        from pdca_harness.config import LeafConfig
        return mock.Mock(check_leaf_concurrency=width, lanes=lanes, leaf_memory_max="",
                         reviewer=LeafConfig(mode="command", family="claude", memory_max=reviewer),
                         advisory_leaves=[{"id": f"a{i}", "family": "claude", "memory_max": m}
                                          for i, m in enumerate(adv)])

    def test_bytes_of(self) -> None:
        from pdca_harness import doctor
        g = 1 << 30
        self.assertEqual(doctor._bytes_of("16G", 64 * g), 16 * g)
        self.assertEqual(doctor._bytes_of("512M", 64 * g), 512 << 20)
        self.assertEqual(doctor._bytes_of("50%", 64 * g), 32 * g)
        self.assertIsNone(doctor._bytes_of("off", 64 * g))
        self.assertIsNone(doctor._bytes_of("", 64 * g))

    def test_concurrent_caps_add_up_against_ram(self) -> None:
        from pdca_harness import doctor
        g = 1 << 30
        self.assertEqual(doctor.check_leaf_budget(self._cfg(1), 64 * g)[0], doctor.OK)
        status, detail = doctor.check_leaf_budget(self._cfg(0), 64 * g)
        self.assertEqual(status, doctor.WARN)
        self.assertIn("36G per lane x 2 lane(s) = 72G", detail)
        self.assertEqual(doctor.check_leaf_budget(self._cfg(0), 128 * g)[0], doctor.OK)
        # width 2 takes the two LARGEST caps: 16G + 8G = 24G per lane
        self.assertIn("24G per lane", doctor.check_leaf_budget(self._cfg(2), 128 * g)[1])

    def test_an_uncapped_concurrent_leaf_warns(self) -> None:
        from pdca_harness import doctor
        status, detail = doctor.check_leaf_budget(self._cfg(0, adv=("off",)), 128 << 30)
        self.assertEqual(status, doctor.WARN)
        self.assertIn("a0 has no memory cap", detail)
