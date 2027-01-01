"""The per-item size budget, read at Plan exit (getwyrd/wyrd-pdca#310).

The budget is the one ``[driver.size_signal]`` already holds for Check's backstop:
``logic_kb`` (production logic per item, tests excluded) and ``logic_files``. Plan asks the
sizer leaf to estimate a brief in THOSE units, so the verdict at Plan and the measurement at
Check speak the same language, and ``[driver].size_budget_guard`` acts on it before Do spends
a round.

## Why the hold reads the sizer, and structure only as a second witness

Measured on this instance's 189 built bundles (2026-12-04), against the outcome "final
logic ≥ 150 KB or ≥ 15 production files" (13 bundles, 7%): no a-priori structural feature
beat 27% precision, and the ones with useful recall sat at 12–17% (``sizing`` band
``oversized``: 78 flagged, 12 true). Holding on that would stop a third of all bundles to
catch ten.

The sizer, asked in the budget's units, was calibrated on 40 of those briefs (all 13 over,
27 under; weighted back to the corpus mix). Haiku never said "over" and its estimates
ran a median 2.9x low — no better than structure. Sonnet ran 1.6x low; its own
``over_budget`` was right 4 of 4 times; "estimate x2 >= budget AND structural oversized"
held ~6 bundles in 100 at ~60% precision and ~54% recall. So the hold reads the model,
scaled (``budget_scale_kb``), with structure as the second witness
(``budget_requires_structural``). Small sample — re-run ``scripts/size-calibrate`` once
~20 new bundles carry recorded budget verdicts.

## How a hold is cleared

Split the brief (``pdca split``; the parent becomes a close disposition and never reaches
Do), or keep it whole on purpose by declaring, in the brief's a-priori text::

    - **Size budget:** accepted — <why this slice must ship as one>

A reason is required: "accepted" alone does not clear it. The verdict is recomputed every
beat (``plan_policy``), so either fix takes effect on the next run.
"""

from __future__ import annotations

import re
from pathlib import Path

from . import size_signal, sizing

#: Brief field a human writes to keep an over-budget slice whole.
FIELD = "Size budget"

_ACCEPT_RE = re.compile(
    r"^\s*[-*]\s*\*\*" + re.escape(FIELD) + r":\*\*\s*accepted\b\s*[—–:-]*\s*(.*)$",
    re.IGNORECASE | re.MULTILINE)


def _num(value) -> int:
    try:
        return max(0, int(value))
    except (TypeError, ValueError, OverflowError):
        return 0


def _scale(cfg, key: str) -> float:
    """``[driver.sizing].<key>``: what the model's estimate is multiplied by before it is
    compared with the budget. The sizer estimates new code; the budget measures unified-diff
    text, removals and context included, and a cheap model reads less than the brief
    names. Measured per instance by ``scripts/size-calibrate`` (2026-12-04, haiku: actual
    is a median 2.9x its estimate). 1.0 when unset or garbled."""
    try:
        v = float(((getattr(cfg, "sizing", None) or {}).get(key, 1.0)))
    except (TypeError, ValueError):
        return 1.0
    return v if 0 < v < 100 else 1.0


def budget(cfg) -> tuple[int, int]:
    """``(logic_kb, logic_files)``: the per-item budget; 0 = that bound is off."""
    th = getattr(cfg, "size_signal", None) or {}
    return _num(th.get("logic_kb")), _num(th.get("logic_files"))


def active(cfg) -> bool:
    return any(budget(cfg))


def prompt_clause(cfg, code_root: Path | None = None) -> str:
    """The sizer prompt's budget paragraph and extra output fields; "" when no budget.
    ``code_root`` is the target checkout the brief's paths are relative to, when known."""
    kb, files = budget(cfg)
    if not (kb or files):
        return ""
    bounds = " and ".join(b for b in (f"{kb} KB" if kb else "",
                                      f"{files} production files" if files else "") if b)
    return (
        "\n\nSIZE BUDGET. This project caps one item at " + bounds + " of PRODUCTION "
        "logic in the final patch. Tests, test fixtures and test-only crates do not count. "
        + (f"Documents ({', '.join(size_signal.doc_globs(cfg))}) do not count either. "
           if size_signal.doc_globs(cfg) else "") +
        "Estimate what the brief, built as written, would add or change in production code, "
        "from the code it names (open it: a 6,000-line file touched in five places is not "
        "five lines)."
        + (f" The target code is checked out at {code_root}; the brief's paths are "
           "relative to it." if code_root else "")
        + " Add to the JSON:\n"
        '  "logic_kb_estimate": <int>, "logic_files_estimate": <int>, '
        '"over_budget": <true|false>, "budget_basis": "<one line: what drives the size>"\n'
        "over_budget is true when either estimate reaches the cap. An over-budget brief "
        "is held before Do for a split, so when over_budget is true, proposed_seams must "
        "cut it into pieces that each fit."
    )


def accepted(brief_path: Path) -> str | None:
    """The human's reason for keeping an over-budget slice whole, or None.

    Read from the a-priori text only (``sizing.apriori_text``): a carry-forward section
    is the driver's, not a Plan decision."""
    try:
        text = sizing.apriori_text(brief_path)
    except OSError:
        return None
    m = _ACCEPT_RE.search(text)
    if not m:
        return None
    reason = m.group(1).strip()
    return reason if len(reason) >= 3 else None


def over(verdict: dict | None, cfg, *, structural_oversized: bool | None = None) -> str:
    """Why the sizer's verdict puts the brief over budget, or "" when it does not (or
    gave no budget reading: a stub, a failed leaf, an old-shape verdict).

    ``[driver.sizing].budget_requires_structural`` (calibrated 2026-12-04): a SCALED
    estimate counts only when the structural score also bands the brief ``oversized``
    (``structural_oversized``). The model's own ``over_budget: true`` counts regardless —
    on the calibration sample it was never wrong. Unknown structure (None) does not gate."""
    if not verdict or not active(cfg):
        return ""
    if (structural_oversized is False
            and (getattr(cfg, "sizing", None) or {}).get("budget_requires_structural")
            and verdict.get("over_budget") is not True):
        return ""
    kb, files = budget(cfg)
    est_kb, est_files = _num(verdict.get("logic_kb_estimate")), _num(
        verdict.get("logic_files_estimate"))
    sk, sf = _scale(cfg, "budget_scale_kb"), _scale(cfg, "budget_scale_files")
    hits = []
    if kb and est_kb * sk >= kb:
        hits.append(f"~{est_kb} KB logic estimated" + (f" (x{sk:g} calibrated: "
                    f"~{est_kb * sk:.0f})" if sk != 1 else "") + f" ≥ {kb} KB")
    if files and est_files * sf >= files:
        hits.append(f"~{est_files} production files estimated" + (
            f" (x{sf:g}: ~{est_files * sf:.0f})" if sf != 1 else "") + f" ≥ {files}")
    if not hits and verdict.get("over_budget") is True:
        hits.append(f"sizer says over budget (~{est_kb} KB, ~{est_files} files)")
    if not hits:
        return ""
    basis = str(verdict.get("budget_basis") or "").strip()
    return "; ".join(hits) + (f" — {basis[:200]}" if basis else "")
