"""Settled-round gate rows (getwyrd/wyrd-pdca#302, upstream eduralph/pdca-harness#1040).

A gate row may declare ``rounds = "settled"``. Under auto-iterate (the only path that
rebuilds without a human), Check then runs in two passes:

* **Pass A** — every ``"every"`` row runs as before; each ``"settled"`` row is recorded as
  :data:`PENDING` instead of run. The size backstop, reviewer, advisory leaves and assembly
  follow, and auto-iterate decides on that §6.
* **Pass B** — only when the bundle would stop for the human (no rebuild): the pending rows
  run on the same reconstructed tree and are spliced into ``check-gates.json``. If any of
  them is not a pass, the reviewer leaf runs again so it can read the new evidence. SUMMARY
  is re-assembled and auto-iterate decides once more. A gating settled row that failed is
  an IMPL item (``assemble._failed_gating_items``), so it rebuilds as it always did.

The invariant: **no bundle reaches the human without every gating row having run on that
exact patch.** A pending row that leaks past Pass B (a crash, a caller that never settles)
is a §6 NEEDS-HUMAN item (``assemble._pending_items``), so the C6 accept-guard refuses it,
and ``driver.run_issue`` settles it on the next ``pdca run``.

Why: a round auto-iterate is about to rebuild never reaches a human, so an expensive row's
verdict on it buys nothing unless it changes the decision. issue_1083 paid C5-mutants for
6,318 s and then 7,200 s (timeout) on two rounds.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

from .config import Config

#: The ``result`` of a settled row Pass A did not run.
PENDING = "pending"
#: Its ``path_line``.
PENDING_REASON = 'deferred to the settled round (rounds = "settled")'

EVERY = "every"
SETTLED = "settled"


def rounds_of(chk: dict) -> str:
    """The row's ``rounds`` value. Anything unrecognised reads as ``"every"`` — fail closed:
    a typo must make the row run MORE often, never skip it — with a warning so it is seen."""
    value = str(chk.get("rounds", EVERY)).strip().lower()
    if value in (EVERY, SETTLED):
        return value
    print(f"gates: row {chk.get('id', '?')}: unknown rounds = {chk.get('rounds')!r} — "
          f"treated as \"every\" (valid: \"every\", \"settled\")", file=sys.stderr)
    return EVERY


def is_settled(chk: dict) -> bool:
    return rounds_of(chk) == SETTLED


def pending_ids(d: Path) -> frozenset[str]:
    """Rule ids of the bundle's rows still :data:`PENDING`. An unreadable or absent record
    has none — there is nothing this module can settle in it."""
    try:
        rec = json.loads((d / "check-gates.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return frozenset()
    return frozenset(r.get("rule_id", "") for r in rec.get("rows", [])
                     if r.get("result") == PENDING)


def settle(d: Path, cfg: Config) -> bool:
    """Pass B: run the bundle's pending rows, re-review on a non-pass, re-assemble.

    Returns True iff anything ran. Callers re-read the bundle afterwards (state, §6): the
    SUMMARY on disk is the one assembled from the settled record."""
    from . import assemble, driver, gates, leaves  # lazy: driver imports this module

    ids = pending_ids(d)
    if not ids:
        return False
    driver._say(f"→ {d.name}: Check — settled round, running {len(ids)} deferred "
                f"row(s): {', '.join(sorted(ids))}…")
    result = gates.run_settled(d, cfg, ids)
    nonpass = sorted(r["rule_id"] for r in result["rows"]
                     if r.get("rule_id") in ids and r.get("result") != "pass")
    if nonpass:
        # The reviewer reads check-gates.json and gate-logs/ (agents/reviewer.md); a
        # settled row's findings (surviving mutants, a batch-review finding) are evidence
        # it judged without. Only the reviewer: the advisory pool is not re-run.
        driver._say(f"→ {d.name}: Check — settled row(s) not green ({', '.join(nonpass)}); "
                    "re-running the reviewer on the new evidence…")
        leaves.run_review(d, cfg)
    driver._size_backstop(d, cfg)
    assemble.assemble_summary(d, cfg)
    return True
