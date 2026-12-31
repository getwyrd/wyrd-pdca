"""Instance `[[doctor.checks]]` rows in pdca.toml, run the way `pdca doctor` runs them."""
import os
import subprocess
import tempfile
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def row(row_id: str) -> dict:
    rows = tomllib.loads((ROOT / "pdca.toml").read_text(encoding="utf-8"))["doctor"]["checks"]
    found = [r for r in rows if r.get("id") == row_id]
    assert len(found) == 1, f"expected one doctor row {row_id!r}, found {len(found)}"
    return found[0]


def run_row(row_id: str, env: dict) -> int:
    return subprocess.run(row(row_id)["cmd"], shell=True, capture_output=True, cwd=ROOT,
                          env=env).returncode


class DevProfileRow(unittest.TestCase):
    """getwyrd/wyrd-pdca#289."""

    def status(self, manifest: str) -> int:
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "Cargo.toml").write_text(manifest, encoding="utf-8")
            return run_row("wyrd dev profile debug", {**os.environ, "WYRD_REPO": tmp})

    def test_warns_when_the_setting_is_missing_or_fuller(self):
        for profile in ("", "[profile.dev]\ndebug = true\n", '[profile.dev]\ndebug = "limited"\n'):
            self.assertNotEqual(self.status("[workspace]\n" + profile), 0, profile)

    def test_passes_at_line_tables_or_lower(self):
        for value in ('"line-tables-only"', '"line-directives-only"', '"none"', "false", "0"):
            self.assertEqual(self.status(f"[profile.dev]\ndebug = {value}\n"), 0, value)


class FdbClusterRows(unittest.TestCase):
    """getwyrd/wyrd-pdca#315: only a cluster file the operator named is checked."""

    ROWS = ("fdb cluster file", "fdb cluster healthy")

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.dir = Path(self.tmp.name)
        self.env = {k: v for k, v in os.environ.items() if k != "WYRD_FDB_CLUSTER_FILE"}
        self.env["PATH"] = f"{self.dir}{os.pathsep}{self.env['PATH']}"
        self.fake("docker", "exit 0")

    def fake(self, name: str, body: str) -> None:
        cli = self.dir / name
        cli.write_text(f"#!/bin/sh\n{body}\n", encoding="utf-8")
        cli.chmod(0o755)

    def fake_fdbcli(self, says: str) -> None:
        # Like the real one, it exits 0 whether or not the cluster answers.
        self.fake("fdbcli", f"echo '{says}'")

    def named(self, path: Path) -> dict:
        return {**self.env, "WYRD_FDB_CLUSTER_FILE": str(path)}

    def test_unset_variable_is_ok(self):
        self.fake_fdbcli("The coordinator(s) have no record")
        for row_id in self.ROWS:
            self.assertEqual(run_row(row_id, self.env), 0, row_id)

    def test_unset_still_warns_when_no_cluster_can_be_started(self):
        self.fake("docker", "exit 1")
        self.assertNotEqual(run_row("fdb cluster healthy", self.env), 0)

    def test_a_missing_file_warns_and_says_to_unset(self):
        self.assertNotEqual(run_row("fdb cluster file", self.named(self.dir / "gone")), 0)
        self.assertIn("Unset it", row("fdb cluster file")["hint"])

    def test_a_down_cluster_warns_and_says_to_unset(self):
        self.fake_fdbcli("The database is unavailable")
        cluster = self.dir / "fdb.cluster"
        cluster.write_text("x:y@127.0.0.1:4500\n", encoding="utf-8")
        self.assertNotEqual(run_row("fdb cluster healthy", self.named(cluster)), 0)
        self.assertIn("Unset it", row("fdb cluster healthy")["hint"])

    def test_a_live_cluster_passes(self):
        self.fake_fdbcli("The database is available.")
        cluster = self.dir / "fdb.cluster"
        cluster.write_text("x:y@127.0.0.1:4500\n", encoding="utf-8")
        for row_id in self.ROWS:
            self.assertEqual(run_row(row_id, self.named(cluster)), 0, row_id)


if __name__ == "__main__":
    unittest.main()
