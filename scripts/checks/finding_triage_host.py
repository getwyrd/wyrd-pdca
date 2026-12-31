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


#: The floor pyproject.toml's `triage` extra declares; an older SDK imports but the call fails.
MIN_SDK = (2, 20)


def sdk_problem(python: str) -> str | None:
    """Why the triage's SDK is unusable in ``python``: absent, or older than :data:`MIN_SDK`."""
    probe = ("import anthropic; v = anthropic.__version__; print(v); "
             f"raise SystemExit(0 if tuple(map(int, v.split('.')[:2])) >= {MIN_SDK} else 3)")
    try:
        got = subprocess.run([python, "-c", probe], capture_output=True, text=True)
    except OSError:
        return f"the driver's interpreter {python} cannot be run"
    if not got.returncode:
        return None
    fix = "make install" if python == sys.executable else f"{python} -m pip install -e '.[triage]'"
    if got.returncode == 3:
        floor = ".".join(map(str, MIN_SDK))
        return f"the `anthropic` SDK in {python} is {got.stdout.strip()}, older than {floor} (`{fix}`)"
    return f"the `anthropic` SDK does not import in {python} (`{fix}`)"


def driver_python(root: Path) -> str | None:
    """The interpreter the triage is imported in, which is the driver's own.

    `pdca doctor` names it in $PDCA_DRIVER_PYTHON. `make install-check` has no driver running,
    so this mirrors how `scripts/pdca` would start one: the venv install, else a source run.
    None when $PDCA_CLI overrides that: a command line does not say which interpreter it uses.
    As there, the venv counts only if its console script is executable, and a source run uses
    $PDCA_PYTHON or `python3`, not the interpreter running this check.
    """
    if os.environ.get("PDCA_DRIVER_PYTHON"):
        return os.environ["PDCA_DRIVER_PYTHON"]
    if os.environ.get("PDCA_CLI"):
        return None
    for script, python in ((".venv/bin/wyrd-pdca", ".venv/bin/python"),
                           (".venv/Scripts/wyrd-pdca.exe", ".venv/Scripts/python.exe")):
        if (root / script).is_file() and os.access(root / script, os.X_OK):
            return str(root / python)
    return os.environ.get("PDCA_PYTHON") or "python3"


def key_problem(cfg: Config) -> str | None:
    """Why the triage would have no usable credential, reading the key file the way it does
    (`finding_triage._key`: stripped, and an unreadable file fails the call)."""
    if os.environ.get("ANTHROPIC_API_KEY"):
        return None
    path = Path(cfg.finding_triage_key_file).expanduser()
    key = ""
    if path.is_file():
        try:
            key = path.read_text(encoding="utf-8").strip()
        except (OSError, UnicodeError):
            return f"no API key: {cfg.finding_triage_key_file} cannot be read"
    if key or os.environ.get("ANTHROPIC_AUTH_TOKEN"):
        return None
    return (f"no API key: {cfg.finding_triage_key_file} is missing or blank and "
            "ANTHROPIC_API_KEY is unset")


def problems(cfg: Config, root: Path) -> list[str]:
    found = []
    python = driver_python(root)
    no_sdk = sdk_problem(python) if python else (
        "PDCA_CLI selects the driver, so its `anthropic` SDK cannot be checked here "
        "(`pdca doctor` checks it from inside the driver)")
    if no_sdk:
        found.append(no_sdk)
    no_key = key_problem(cfg)
    if no_key:
        found.append(no_key)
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
