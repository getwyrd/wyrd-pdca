"""Settled-round gate rows (getwyrd/wyrd-pdca#302, upstream eduralph/pdca-harness#1040).

A gate row may declare ``rounds = "settled"``. Under auto-iterate (the only path that
rebuilds without a human), Check then runs in two passes:

* **Pass A** — every ``"every"`` row runs as before; each ``"settled"`` row is recorded as
  :data:`PENDING` instead of run. The size backstop, reviewer, advisory leaves and assembly
  follow, and auto-iterate decides on that §6.
* **Pass B** — only when the bundle would stop for the human (no rebuild) AND the round is
  ready for acceptance: §6 holds no implementation-level (IMPL) finding (:func:`open_impl`).
  A hand-over that still has IMPL work (the size backstop or the budget stopped the loop)
  cannot be accepted as it stands, so the rows stay pending: the human iterates, or runs
  them with ``pdca run <id>``. That holds for advisory rows only: while a gating row is
  pending, Pass B always runs (:func:`pending_gating_ids`, wyrd-pdca#363). Otherwise the pending rows run on the same reconstructed tree and are spliced into ``check-gates.json``. If any of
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

import contextlib
import json
import os
import re
import sys
import threading
from collections.abc import Iterator
from pathlib import Path

from .config import Config

#: Written before Pass B runs its rows and removed only once the re-review and the SUMMARY
#: re-assembly have finished. ``run_settled`` replaces the pending rows first, so without
#: it an interruption between the two leaves no pending row to resume from: the bundle
#: reads AWAITING_SIGNOFF with Pass A's SUMMARY ("never ran") and a reviewer that never
#: saw the settled evidence. Archived by an iterate (``state.DOWNSTREAM_OF_BRIEF``).
MARKER = "settle-pending.json"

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


def pending_gating_ids(d: Path) -> frozenset[str]:
    """Rule ids of the bundle's GATING rows still :data:`PENDING` (each row records its
    ``gating`` flag; a row without one is gating, as in ``gates``). Pass B may never be
    skipped while one is pending: that is the invariant above (wyrd-pdca#363)."""
    try:
        rec = json.loads((d / "check-gates.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return frozenset()
    return frozenset(r.get("rule_id", "") for r in rec.get("rows", [])
                     if r.get("result") == PENDING and r.get("gating", True))


def _marked_ids(d: Path) -> frozenset[str] | None:
    """The ids an unfinished settled round ran, or None when there is no marker."""
    p = d / MARKER
    if not p.is_file():
        return None
    try:
        ids = json.loads(p.read_text(encoding="utf-8")).get("ids", [])
    except (OSError, ValueError, AttributeError):
        ids = []
    return frozenset(str(i) for i in ids if isinstance(i, str))


def needs_settle(d: Path) -> bool:
    """A pending row to run, or a settled round interrupted before it finished."""
    return bool(pending_ids(d)) or (d / MARKER).is_file()


#: A ``path:line`` in a §6 row.
_LOCATION = re.compile(r"[\w./-]+\.\w+:\d+")


def _mentions(row: str, token: str) -> bool:
    """``token`` stands in ``row`` whole: ``a.rs:3`` is not part of ``a.rs:30``,
    ``x/a.rs:3`` or ``a.rs:3-9``, nor ``lint`` of ``lint-extra``."""
    return re.search(rf"(?<![\w./-]){re.escape(token)}(?![\w-]|[./]\w|:\d)", row) is not None


def open_impl(d: Path, cfg: Config) -> list[str]:
    """The implementation-level work a rebuild still has to do on this round, so it is not
    ready for acceptance: the §6 IMPL findings (a red gating row is one), or, with the
    finding triage live and its record usable, what the triage would rebuild for. What the
    human has ticked in §6 is cleared (wyrd-pdca#360, #362); with every §6 row ticked,
    nothing is left. If this cannot be read, nothing is reported: the settled rows then run
    (more evidence, never less).

    INSTANCE DELTA (eduralph/pdca-harness#1175): the ticks.
    INSTANCE DELTA (eduralph/pdca-harness#1151): the live triage (wyrd-pdca#364)."""
    from . import assemble, autoiterate, finding_triage, signoff  # lazy: import cycles
    try:
        summary = d / "SUMMARY.md"

        def rows(lines: list[str]) -> list[str]:   # case kept: locations are case-sensitive
            return [" ".join(x.strip()[len("- [ ]"):].split()) for x in lines]

        ticked = rows(signoff.cleared_needs_human(summary))
        still_open = rows(signoff.open_needs_human(summary))
        if ticked and not still_open:
            return []

        def cleared(text: str, where: str = "", gate: bool = False) -> bool:
            key, where = autoiterate._norm(text), " ".join(where.split())
            if not key:
                return False

            def exact(row: str) -> bool:
                return autoiterate._norm(row) == key

            def about(row: str) -> bool:
                row_text = autoiterate._norm(row)
                if gate:   # the row assembly renders for this gate, not a longer name's
                    return row_text.startswith(f"{key} failed (gating)")
                if where and _mentions(row, where):
                    return True
                # The wording, unless the row places it somewhere else.
                return _mentions(row_text, key) and not (where and _LOCATION.search(row))

            # An open row wins over a ticked one; an exact row over a looser match. A bare
            # text match says nothing about a gate (wyrd-pdca#415), nor outweighs a row
            # still open at the finding's own location (wyrd-pdca#414).
            if not gate:
                if any(map(exact, still_open)):
                    return False
                if (any(map(exact, ticked))
                        and not (where and any(_mentions(r, where) for r in still_open))):
                    return True
            return not any(map(about, still_open)) and any(map(about, ticked))

        record = finding_triage.live_record(d, cfg)
        if record is None:
            return [i.text for i in assemble.collect_needs_human(d, cfg)
                    if i.kind == assemble.IMPL and not cleared(i.text)]
        r = record["routing"]
        return ([f["summary"] for f in r["rebuild_for"] + r["ai_decided"]
                 if not cleared(f["summary"], f["path_line"])]
                + [g for g in r["gating_red"] if not cleared(g, gate=True)])
    except Exception:  # noqa: BLE001 — unreadable §6: fall back to running the rows
        return []


def _human_acts(d: Path) -> tuple:
    """What a sign-off changes: the recorded decision, §9, and the attempt (an iterate
    applied). §6 ticks are not here: assembly carries them over.

    INSTANCE DELTA (eduralph/pdca-harness#1175): wyrd-pdca#335."""
    from . import finding_triage, signoff
    try:
        decision = (d / "signoff-decision").read_bytes()
    except OSError:
        decision = None
    return (decision, signoff.outcome_token(d / "SUMMARY.md"), finding_triage._attempt(d))


def _review_predates_gates(d: Path) -> bool:
    """The reviewer's artifact is missing or older than the settled gate record — it never
    read the settled evidence."""
    review, record = d / "check-review.md", d / "check-gates.json"
    try:
        return review.stat().st_mtime < record.stat().st_mtime
    except OSError:
        return True


class SettlementRunning(RuntimeError):
    """Refused: another process or thread holds the bundle's guard."""


_HELD = threading.local()   # the bundles whose guard this thread holds

def _lock_windows(msvcrt, fd: int, *, wait: bool) -> None:
    """``flock`` with Windows' byte-range lock. Only contention is retried, or reported as
    :class:`BlockingIOError`: a filesystem that cannot lock at all raises what it raised
    (wyrd-pdca#413)."""
    from . import drive_claim

    os.lseek(fd, 0, os.SEEK_SET)
    while True:      # LK_LOCK gives up after ten tries; flock waits
        try:
            msvcrt.locking(fd, msvcrt.LK_LOCK if wait else msvcrt.LK_NBLCK, 1)
            return
        except OSError as exc:
            if not drive_claim._contended(exc):
                raise
            if not wait:
                raise BlockingIOError from None


# ``fcntl`` is Unix-only and cli.py imports this module at load time (as in :mod:`act`).
if os.name == "nt":  # pragma: no cover — exercised only on Windows
    import msvcrt

    def _flock(fd: int, *, wait: bool) -> None:
        _lock_windows(msvcrt, fd, wait=wait)
else:
    import fcntl

    def _flock(fd: int, *, wait: bool) -> None:
        fcntl.flock(fd, fcntl.LOCK_EX | (0 if wait else fcntl.LOCK_NB))


@contextlib.contextmanager
def guard(d: Path, cfg: Config, *, wait: bool = False) -> Iterator[None]:
    """One writer of a bundle's attempt at a time. Pass B holds it for all of it (the rows
    can take hours) and everything that records a sign-off, moves or re-runs the attempt
    takes it too: ``driver.advance`` (every beat, an iterate's archive included), ``pdca
    signoff`` / ``gates`` / ``split --accept`` / ``cleanup``, and the flow's decisions.
    Without ``wait`` a held guard raises :class:`SettlementRunning`, so nothing is archived
    or rewritten under a running gate; Pass B waits, then finds nothing left to do or resumes
    what an interrupted one left. Re-entrant in one thread. An OS lock, dropped when its
    process ends: the marker a crashed Pass B leaves blocks only an accept, never a resume
    or an iterate. The lock files sit with the drive claims, outside every bundle.

    INSTANCE DELTA (eduralph/pdca-harness#1175): wyrd-pdca#335."""
    from . import drive_claim

    if not d.is_dir():   # no bundle, nothing to guard
        yield
        return
    # Named for the resolved bundle, as the drive claim is, so two paths to it share a lock.
    name = f"settle-{drive_claim._claim_file(cfg, d).name}"
    held = _HELD.__dict__.setdefault("names", set())
    if name in held:
        yield
        return
    path = Path(cfg.process_dir) / drive_claim.CLAIMS_DIR / name
    path.parent.mkdir(parents=True, exist_ok=True)
    fd = os.open(path, os.O_RDWR | os.O_CREAT)
    try:
        try:
            try:
                _flock(fd, wait=False)
            except BlockingIOError:
                if not wait:
                    raise
                # A sign-off session can hold it for hours: say why nothing moves.
                print(f"{d.name}: waiting — another run holds this bundle (a sign-off "
                      "session, or a settled round)…", file=sys.stderr, flush=True)
                _flock(fd, wait=True)
        except BlockingIOError:
            raise SettlementRunning(
                f"{d.name} is busy: a settled round, a sign-off session, or another command "
                "changing this attempt, is running. Nothing was changed; try again when it "
                "ends.") from None
        held.add(name)
        try:
            yield
        finally:
            held.discard(name)
    finally:
        os.close(fd)   # releases the lock


def settle(d: Path, cfg: Config) -> bool:
    """:func:`_settle` under :func:`guard`.

    INSTANCE DELTA (eduralph/pdca-harness#1175): wyrd-pdca#335."""
    with guard(d, cfg, wait=True):
        return _settle(d, cfg)


def _settle(d: Path, cfg: Config) -> bool:
    """Pass B: run the bundle's pending rows, re-review on a non-pass, re-assemble.

    Resumable: a marker (:data:`MARKER`) spans the whole of Pass B, so an interrupted
    round resumes at the re-review and assembly without re-running the paid gates.

    Returns True iff anything ran. Callers re-read the bundle afterwards (state, §6): the
    SUMMARY on disk is the one assembled from the settled record."""
    from . import assemble, driver, finding_triage, gates, leaves, signoff  # lazy: driver imports this

    marker = d / MARKER
    resumed = False
    # INSTANCE DELTA (eduralph/pdca-harness#1175), wyrd-pdca#335: under the guard, and
    # only on a bundle not signed off while this waited for it.
    if signoff.is_set(d / "SUMMARY.md"):   # as ``state`` reads a sign-off
        return False
    before = _human_acts(d)
    ids = pending_ids(d)
    if ids:
        marker.write_text(json.dumps({"ids": sorted(ids)}) + "\n", encoding="utf-8")
        driver._say(f"→ {d.name}: Check — settled round, running {len(ids)} deferred "
                    f"row(s): {', '.join(sorted(ids))}…")
        gates.run_settled(d, cfg, ids)
    else:
        marked = _marked_ids(d)
        if marked is None:
            return False
        ids, resumed = marked, True
        driver._say(f"→ {d.name}: Check — resuming an interrupted settled round "
                    f"({', '.join(sorted(ids)) or 'rows unknown'}): review + assembly…")
    try:
        rec = json.loads((d / "check-gates.json").read_text(encoding="utf-8"))
        rows = rec.get("rows", []) if isinstance(rec, dict) else []
    except (OSError, ValueError):
        rows = []
    nonpass = sorted(r["rule_id"] for r in rows if isinstance(r, dict)
                     and r.get("rule_id") in ids and r.get("result") != "pass")
    if resumed and not ids:
        # A marker we cannot read: re-review rather than guess the evidence was seen.
        nonpass = ["(unknown)"]
    if nonpass and (not resumed or _review_predates_gates(d)):
        # The reviewer reads check-gates.json and gate-logs/ (agents/reviewer.md); a
        # settled row's findings (surviving mutants, a batch-review finding) are evidence
        # it judged without. Only the reviewer: the advisory pool is not re-run.
        driver._say(f"→ {d.name}: Check — settled row(s) not green ({', '.join(nonpass)}); "
                    "re-running the reviewer on the new evidence…")
        leaves.run_review(d, cfg)
    driver._size_backstop(d, cfg)
    # Pass B changed the evidence (settled rows, maybe a re-review): triage it again so the
    # triage describes the round actually handed over or rebuilt (#331 review).
    # INSTANCE DELTA (eduralph/pdca-harness#1175): a §6 tick made while the model was asked
    # makes the triage discard its result. Ask again rather than finish the round on Pass
    # A's stale record; if it keeps changing, the marker stays for a later resume.
    for _ in range(2):
        asked = finding_triage.fingerprint(d)
        finding_triage.run(d, cfg)
        if (not finding_triage.enabled(cfg) or _human_acts(d) != before
                or finding_triage.fingerprint(d) == asked):
            break
    else:
        driver._say(f"→ {d.name}: the bundle kept changing during the finding triage; "
                    "settled round left to resume")
        return True
    # INSTANCE DELTA (eduralph/pdca-harness#1175): every sign-off command is refused while
    # the guard is held; this catches a §9 edited by hand, or a decision a sign-off session
    # wrote meanwhile (wyrd-pdca#335).
    if _human_acts(d) != before:
        driver._say(f"→ {d.name}: a sign-off was recorded during the settled round; "
                    "SUMMARY left as it is")
        # The marker stays: final assembly has not happened, so a later run must still
        # be able to settle (and a new attempt's marker is never this round's to remove).
        return True
    # `settling`: this assembly is the one that finishes the round, so the marker still on
    # disk is ours, not an interruption — without it every finished round wrote the
    # INTERRUPTED item into §6 (eduralph/pdca-harness#1120). The marker goes only after the
    # SUMMARY is written, so a crash during assembly still resumes; one between the two
    # leaves a finished SUMMARY and a stale marker, which the next `pdca run` clears.
    assemble.assemble_summary(d, cfg, settling=True)
    marker.unlink(missing_ok=True)
    return True
