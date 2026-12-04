"""Cycle cost: per-gate and per-leaf wall time across rounds and cycles
(getwyrd/wyrd-pdca#306, upstream eduralph/pdca-harness#406).

The data was always recorded — every gate row carries ``duration_secs`` in
``check-gates.json`` and every sampled leaf writes ``elapsed`` to its ``*.memory.jsonl`` —
but nothing aggregated it, so the cycle slowed for four months before anyone felt it
(C5-mutants: 80 s → 208 s → 629 s monthly median, Aug → Nov 2026). This module reads it
back, per bundle and across bundles, for the Act index.

Read-only and best-effort: a missing or garbled file is "not measured", never 0, and
nothing here raises into the index.
"""

from __future__ import annotations

import json
import re
import statistics
from pathlib import Path

#: A month's median must exceed the previous month's by this factor to be flagged.
GROWTH_FLAG = 1.5
#: …and both months need at least this many samples, so one outlier run can't flag.
MIN_SAMPLES = 3

_START_RE = re.compile(r"^# start: (\d{4}-\d{2})", re.MULTILINE)


def rounds(bundle: Path) -> list[Path]:
    """The bundle's round directories that ran Check: archived ``iteration-v*/`` in order,
    then the live round at the bundle root."""
    def num(p: Path) -> int:
        try:
            return int(p.name.removeprefix("iteration-v"))
        except ValueError:
            return 1 << 30
    archived = sorted((p for p in bundle.glob("iteration-v*") if p.is_dir()), key=num)
    return [r for r in [*archived, bundle] if (r / "check-gates.json").is_file()]


def _gate_rows(round_dir: Path) -> list[dict]:
    try:
        rec = json.loads((round_dir / "check-gates.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return []
    # Any other shape (a list, a scalar — a fixture or a garbled write) is "not measured":
    # nothing in this module may raise into the Act index.
    rows = rec.get("rows", []) if isinstance(rec, dict) else []
    return [r for r in rows if isinstance(r, dict)] if isinstance(rows, list) else []


def _secs(value) -> float | None:
    try:
        v = float(value)
    except (TypeError, ValueError):
        return None
    return v if v >= 0 and v != float("inf") else None


def _leaf_elapsed(path: Path) -> float | None:
    """A leaf's wall time from its memory telemetry, to the sampling interval: the last
    ``elapsed`` sample of EACH spawn, summed. A retry appends a fresh ``{"event": "spawn"}``
    record and restarts ``elapsed`` at 0, so the last sample alone would drop every failed
    attempt — and retry-heavy cycles are exactly the slow ones."""
    total, last, seen = 0.0, None, False
    try:
        with path.open(encoding="utf-8", errors="replace") as fh:
            for line in fh:
                try:
                    rec = json.loads(line)
                    if rec.get("event") == "spawn":
                        total += last or 0.0
                        last = None
                        continue
                    v = _secs(rec.get("elapsed"))
                except (ValueError, AttributeError):
                    continue
                if v is not None:
                    last, seen = v, True
    except OSError:
        return None
    return total + (last or 0.0) if seen else None


def round_month(round_dir: Path) -> str:
    """``YYYY-MM`` the round's gates ran, from the first gate log header — file mtimes are
    useless here (a checkout rewrites them all). "" when no log says."""
    for r in _gate_rows(round_dir):
        log = r.get("log")
        if not log:
            continue
        try:
            with (round_dir / log).open(encoding="utf-8", errors="replace") as fh:
                m = _START_RE.search(fh.read(2000))
        except OSError:
            continue
        if m:
            return m.group(1)
    return ""


def round_cost(round_dir: Path) -> dict:
    """``{"gates": {rule_id: secs}, "leaves": {leaf: secs}}`` for one round."""
    gates = {}
    for r in _gate_rows(round_dir):
        v = _secs(r.get("duration_secs"))
        if v is not None and r.get("rule_id"):
            gates[r["rule_id"]] = v
    leaves = {}
    for p in sorted(round_dir.glob("*.memory.jsonl")):
        v = _leaf_elapsed(p)
        if v is not None:
            leaves[p.name.removesuffix(".memory.jsonl")] = v
    return {"gates": gates, "leaves": leaves}


def bundle_cost(bundle: Path) -> dict | None:
    """Summed over the bundle's rounds: ``rounds``, ``gates``/``leaves`` totals per name,
    ``gates_max`` (the slowest single run per gate, what a budget is checked against).
    None when no round recorded anything."""
    rs = rounds(bundle)
    gates: dict[str, float] = {}
    gates_max: dict[str, float] = {}
    leaves: dict[str, float] = {}
    for r in rs:
        c = round_cost(r)
        for k, v in c["gates"].items():
            gates[k] = gates.get(k, 0.0) + v
            gates_max[k] = max(gates_max.get(k, 0.0), v)
        for k, v in c["leaves"].items():
            leaves[k] = leaves.get(k, 0.0) + v
    if not gates and not leaves:
        return None
    return {"rounds": len(rs), "gates": gates, "gates_max": gates_max, "leaves": leaves}


def hms(secs: float) -> str:
    s = int(round(secs))
    h, rem = divmod(s, 3600)
    m, s = divmod(rem, 60)
    if h:
        return f"{h}h{m:02d}m"
    if m:
        return f"{m}m{s:02d}s"
    return f"{s}s"


def budgets(gates_checks: list[dict]) -> dict[str, float]:
    """``budget_secs`` per gate row id (optional row key; advisory, Check ignores it)."""
    out = {}
    for chk in gates_checks or []:
        v = _secs(chk.get("budget_secs"))
        if v and chk.get("id"):
            out[chk["id"]] = v
    return out


def line(cost: dict | None, budget: dict[str, float] | None = None) -> str:
    """One index line: totals, the slowest gate, and any gate run over its budget."""
    if not cost:
        return "- cost: — (not measured)"
    g, lv = sum(cost["gates"].values()), sum(cost["leaves"].values())
    out = f"- cost: {cost['rounds']} round(s), gates {hms(g)}"
    if cost["gates"]:
        top, secs = max(cost["gates"].items(), key=lambda kv: kv[1])
        out += f" (slowest {top} {hms(secs)})"
    out += f", leaves {hms(lv)}"
    over = [f"{k} {hms(cost['gates_max'][k])} > {hms(b)}"
            for k, b in sorted((budget or {}).items())
            if cost["gates_max"].get(k, 0.0) > b]
    if over:
        out += " — ⚠ over budget: " + "; ".join(over)
    return out


def monthly(bundles: list[Path]) -> dict[str, dict[str, list[float]]]:
    """``{name: {YYYY-MM: [per-run secs]}}`` for every gate (by rule id) and leaf
    (``leaf:<name>``), one sample per round."""
    out: dict[str, dict[str, list[float]]] = {}
    for b in bundles:
        for r in rounds(b):
            month = round_month(r)
            if not month:
                continue
            c = round_cost(r)
            for k, v in c["gates"].items():
                out.setdefault(k, {}).setdefault(month, []).append(v)
            for k, v in c["leaves"].items():
                out.setdefault(f"leaf:{k}", {}).setdefault(month, []).append(v)
    return out


def trend_lines(bundles: list[Path], *, last: int = 4) -> list[str]:
    """The ``## Cycle cost trend`` block: monthly median per gate and leaf over the last
    ``last`` months, flagging a month that grew past :data:`GROWTH_FLAG` × the one before."""
    data = monthly(bundles)
    months = sorted({m for per in data.values() for m in per})[-last:]
    lines = ["## Cycle cost trend (monthly median per run; n = runs)"]
    if not months:
        return lines + ["- (no timed gate or leaf runs recorded)"]
    lines.append("| row | " + " | ".join(months) + " |")
    lines.append("|---|" + "---|" * len(months))
    flags = []
    for name in sorted(data):
        per = data[name]
        cells, prev = [], None
        for m in months:
            vals = per.get(m, [])
            if not vals:
                cells.append("—")
                prev = None
                continue
            med = statistics.median(vals)
            cells.append(f"{hms(med)} (n{len(vals)})")
            if (prev is not None and len(vals) >= MIN_SAMPLES and prev[1] >= MIN_SAMPLES
                    and prev[0] > 0 and med > GROWTH_FLAG * prev[0]):
                flags.append(f"- ⚠ {name}: {m} median {hms(med)} is {med / prev[0]:.1f}× "
                             f"the month before ({hms(prev[0])})")
            prev = (med, len(vals))
        lines.append(f"| {name} | " + " | ".join(cells) + " |")
    return lines + ([""] + flags if flags else [])
