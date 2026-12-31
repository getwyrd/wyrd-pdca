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


if __name__ == "__main__":
    unittest.main()
