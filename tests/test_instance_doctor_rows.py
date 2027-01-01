"""Instance `[[doctor.checks]]` rows in pdca.toml, run the way `pdca doctor` runs them."""
import os
import shutil
import subprocess
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path
from types import SimpleNamespace

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "src"))
from pdca_harness import doctor  # noqa: E402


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

    def test_unset_without_the_server_image_warns(self):
        self.fake("docker", '[ "$1" != image ]')
        self.assertNotEqual(run_row("fdb cluster healthy", self.env), 0)
        self.assertIn("docker pull", row("fdb cluster healthy")["hint"])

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


class FindingTriageHost(unittest.TestCase):
    """getwyrd/wyrd-pdca#380: `doctor` and `install-check` say when the triage cannot run."""

    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        (self.root / "src").symlink_to(ROOT / "src")
        for rel in ("scripts/bootstrap-tools.sh", "scripts/checks/finding_triage_host.py"):
            (self.root / rel).parent.mkdir(parents=True, exist_ok=True)
            if (ROOT / rel).is_file():
                shutil.copy(ROOT / rel, self.root / rel)
        self.key = self.root / "key"
        self.configure("api")
        self.env = {k: v for k, v in os.environ.items()
                    if k not in ("ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN",
                                 "PDCA_LEAVES_MODE", "PDCA_DRIVER_PYTHON", "PDCA_PYTHON", "PDCA_CLI")}

    def configure(self, mode: str) -> None:
        (self.root / "pdca.toml").write_text(
            f'[finding_triage]\nmode = "{mode}"\nkey_file = "{self.key}"\n', encoding="utf-8")

    def host(self, *, sdk: bool, key: bool) -> None:
        python = self.root / ".venv" / "bin" / "python"   # stands in for the driver's venv
        python.parent.mkdir(parents=True, exist_ok=True)
        python.write_text(f"#!/bin/sh\nexit {0 if sdk else 1}\n", encoding="utf-8")
        python.chmod(0o755)
        (python.parent / "wyrd-pdca").write_text("", encoding="utf-8")
        (python.parent / "wyrd-pdca").chmod(0o755)
        if key:
            self.key.write_text("k\n", encoding="utf-8")
        else:
            self.key.unlink(missing_ok=True)

    def check(self) -> subprocess.CompletedProcess:
        return subprocess.run([sys.executable, str(self.root / "scripts/checks/finding_triage_host.py")],
                              capture_output=True, text=True, env=self.env)

    def test_a_ready_host_passes(self):
        self.host(sdk=True, key=True)
        self.assertEqual(self.check().returncode, 0)

    def test_a_missing_sdk_or_key_is_named(self):
        for sdk, key, word in ((False, True, "SDK"), (True, False, "API key")):
            self.host(sdk=sdk, key=key)
            got = self.check()
            self.assertEqual(got.returncode, 1, word)
            self.assertIn(word, got.stdout)

    def stub(self, name: str, rc: int) -> str:
        path = self.root / name
        path.write_text(f"#!/bin/sh\nexit {rc}\n", encoding="utf-8")
        path.chmod(0o755)
        return str(path)

    def test_the_drivers_interpreter_is_probed_over_the_venv(self):
        for venv_has_sdk, driver_rc, want in ((True, 1, 1), (False, 0, 0)):
            self.host(sdk=venv_has_sdk, key=True)
            self.env["PDCA_DRIVER_PYTHON"] = self.stub("driver-python", driver_rc)
            self.assertEqual(self.check().returncode, want, venv_has_sdk)

    def test_a_venv_without_the_console_script_is_not_the_driver(self):
        self.host(sdk=True, key=True)
        (self.root / ".venv" / "bin" / "wyrd-pdca").unlink()
        self.env["PDCA_PYTHON"] = self.stub("source-python", 1)
        self.assertEqual(self.check().returncode, 1)

    def test_a_console_script_that_cannot_run_is_not_the_driver(self):  # #408
        self.host(sdk=True, key=True)
        (self.root / ".venv" / "bin" / "wyrd-pdca").chmod(0o644)
        self.env["PDCA_PYTHON"] = self.stub("source-python", 1)
        self.assertEqual(self.check().returncode, 1)

    def test_a_source_run_probes_python3_not_this_interpreter(self):  # #408
        self.host(sdk=True, key=True)
        (self.root / ".venv" / "bin" / "wyrd-pdca").unlink()
        self.env.pop("PDCA_PYTHON", None)
        (self.root / "bin").mkdir()
        self.stub("bin/python3", 1)
        self.env["PATH"] = f"{self.root / 'bin'}{os.pathsep}{self.env.get('PATH', '')}"
        self.assertEqual(self.check().returncode, 1)

    def test_a_cli_override_is_not_vouched_for_by_the_venv(self):
        self.host(sdk=True, key=True)
        self.env["PDCA_CLI"] = "/elsewhere/wyrd-pdca"
        got = self.check()
        self.assertEqual(got.returncode, 1)
        self.assertIn("cannot be checked", got.stdout)
        self.env["PDCA_DRIVER_PYTHON"] = self.stub("driver-python", 0)   # `pdca doctor` knows
        self.assertEqual(self.check().returncode, 0)

    def test_a_blank_or_unreadable_key_file_is_no_key(self):
        self.host(sdk=True, key=True)
        for content in (b" \n\t\n", b"\xff\xfe"):
            self.key.write_bytes(content)
            got = self.check()
            self.assertEqual(got.returncode, 1, content)
            self.assertIn("API key", got.stdout)

    def test_doctor_names_its_own_interpreter_to_a_row(self):
        cfg = SimpleNamespace(root=self.root)   # probe reads nothing else
        cmd = f'test "$PDCA_DRIVER_PYTHON" = "{sys.executable}"'
        self.assertEqual(doctor.probe(cmd, cfg), 0)

    def test_an_sdk_below_the_declared_floor_is_named(self):
        package = self.root / "fake" / "anthropic"
        package.mkdir(parents=True)
        self.host(sdk=True, key=True)
        self.env.update(PDCA_DRIVER_PYTHON=sys.executable, PYTHONPATH=str(package.parent))
        for version, want in (("2.19.9", 1), ("2.20.0", 0), ("3.0.0", 0)):
            (package / "__init__.py").write_text(f'__version__ = "{version}"\n', encoding="utf-8")
            shutil.rmtree(package / "__pycache__", ignore_errors=True)
            got = self.check()
            self.assertEqual(got.returncode, want, f"{version}: {got.stdout}{got.stderr}")
            self.assertEqual("older than 2.20" in got.stdout, bool(want), version)

    def test_the_floor_matches_pyproject(self):
        extra = tomllib.loads((ROOT / "pyproject.toml").read_text(encoding="utf-8"))
        self.assertEqual(extra["project"]["optional-dependencies"]["triage"], ["anthropic>=2.20"])
        self.assertIn("MIN_SDK = (2, 20)", (ROOT / "scripts/checks/finding_triage_host.py")
                      .read_text(encoding="utf-8"))

    def test_the_doctor_row_starts_the_check_with_the_drivers_interpreter(self):
        env = {**self.env, "PDCA_DRIVER_PYTHON": self.stub("driver-python", 7)}
        self.assertEqual(run_row("finding-triage host", env), 7)

    def test_off_mode_needs_nothing(self):
        self.configure("off")
        self.host(sdk=False, key=False)
        got = self.check()
        self.assertEqual((got.returncode, got.stdout), (0, ""))

    def test_the_doctor_row_runs_the_check_as_a_warning(self):
        self.assertEqual(row("finding-triage host")["level"], "WARN")
        self.assertIn("finding_triage_host.py", row("finding-triage host")["cmd"])

    def test_install_check_warns(self):
        self.host(sdk=False, key=True)
        got = subprocess.run(["bash", str(self.root / "scripts/bootstrap-tools.sh"), "--check"],
                             capture_output=True, text=True,
                             env={**self.env, "PYTHON": sys.executable})
        self.assertRegex(got.stdout, r"WARN\s+finding triage\s+.*SDK")


if __name__ == "__main__":
    unittest.main()
