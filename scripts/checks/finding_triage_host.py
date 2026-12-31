#!/usr/bin/env python3
"""Can this host run the finding triage? (getwyrd/wyrd-pdca#380)

INSTANCE DELTA (eduralph/pdca-harness#1151): part of the local finding-triage prototype.

With ``[finding_triage].mode = "api"`` a host without the SDK or a key only leaves a
"triage unavailable" note in each bundle, so shadow data is lost unnoticed. This says so
before a cycle starts: `pdca doctor` (a WARN row) and `make install-check` both run it.

Exit 0 — the triage can run (one line), or is not in "api" mode (silent).
Exit 1 — it cannot; the line says what is missing.
"""
from __future__ import annotations

import argparse
import os
import subprocess
import sys
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "src"))
from pdca_harness.config import Config  # noqa: E402  (the package is dependency-free)


def driver_python(root: Path) -> str:
    """The interpreter a run uses: the project venv when there is one, else this one."""
    for rel in (".venv/bin/python", ".venv/Scripts/python.exe"):
        if (root / rel).is_file():
            return str(root / rel)
    return sys.executable


def problems(cfg: Config, root: Path) -> list[str]:
    found = []
    python = driver_python(root)
    if subprocess.run([python, "-c", "import anthropic"], capture_output=True).returncode:
        fix = "make install" if python == sys.executable else f"{python} -m pip install -e '.[triage]'"
        found.append(f"the `anthropic` SDK does not import in {python} (`{fix}`)")
    key = Path(cfg.finding_triage_key_file).expanduser()
    if not (os.environ.get("ANTHROPIC_API_KEY") or os.environ.get("ANTHROPIC_AUTH_TOKEN")
            or (key.is_file() and key.stat().st_size)):
        found.append(f"no API key: {cfg.finding_triage_key_file} is missing or empty and "
                     "ANTHROPIC_API_KEY is unset")
    return found


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[2])
    root = ap.parse_args(argv).root.resolve()
    cfg = Config.load(root)
    if cfg.finding_triage_mode != "api":
        return 0
    found = problems(cfg, root)
    print("; ".join(found) if found else "finding-triage SDK and key present")
    return 1 if found else 0


if __name__ == "__main__":
    sys.exit(main())
