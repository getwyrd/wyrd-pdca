"""Token usage per leaf attempt (eduralph/pdca-harness#1207).

One JSON line per headless leaf attempt in ``<bundle>/usage.jsonl``, read from the event
stream the driver already drains. The file accumulates across rounds (it is not archived),
so a bundle's total covers every iteration.

An attempt whose stream reported no usage (killed, or a family with no stream) is recorded
``"measured": false`` with null counts, never zero. Interactive leaves have no stream and
get no row. Recording is best effort: it never fails a leaf or changes a decision.
"""
from __future__ import annotations

import datetime as _dt
import json
import sys
from pathlib import Path

USAGE_LOG = "usage.jsonl"

_FIELDS = ("input_tokens", "cache_read_tokens", "cache_write_tokens", "output_tokens")
# claude's ``result.modelUsage`` (per model, sub-agents included) and ``result.usage``.
_CLAUDE_MODEL = ("inputTokens", "cacheReadInputTokens", "cacheCreationInputTokens",
                 "outputTokens")
_CLAUDE_MAIN = ("input_tokens", "cache_read_input_tokens", "cache_creation_input_tokens",
                "output_tokens")


def _count(value) -> int:
    return value if isinstance(value, int) and not isinstance(value, bool) else 0


class Collector:
    """An ``on_event`` observer that keeps the usage one attempt's stream reports."""

    def __init__(self) -> None:
        self.counts: dict | None = None
        self.models: list[str] = []

    def __call__(self, ev: dict) -> None:
        kind = ev.get("type")
        if kind == "result":
            self._claude(ev)
        elif kind == "turn.completed":
            self._codex(ev)

    def _claude(self, ev: dict) -> None:
        # The session's totals so far, so the newest ``result`` replaces an earlier one.
        # Never summed from the ``assistant`` events: their output counts are partial.
        per_model = ev.get("modelUsage")
        if isinstance(per_model, dict) and per_model:
            rows = [u for u in per_model.values() if isinstance(u, dict)]
            names, keys = sorted(per_model), _CLAUDE_MODEL
        elif isinstance(ev.get("usage"), dict):
            rows, names, keys = [ev["usage"]], [], _CLAUDE_MAIN
        else:
            return
        counts = {f: sum(_count(u.get(k)) for u in rows) for f, k in zip(_FIELDS, keys)}
        if any(counts.values()):
            self.counts, self.models = counts, names

    def _codex(self, ev: dict) -> None:
        u = ev.get("usage")
        if not isinstance(u, dict):
            return
        cached = _count(u.get("cached_input_tokens"))
        turn = {"input_tokens": max(_count(u.get("input_tokens")) - cached, 0),
                "cache_read_tokens": cached,
                "output_tokens": _count(u.get("output_tokens"))}
        if not any(turn.values()):
            return
        seen = self.counts or {}
        # codex reports no cache writes: null, not zero.
        self.counts = {f: (None if f not in turn else (seen.get(f) or 0) + turn[f])
                       for f in _FIELDS}


class Log:
    """The rows one leaf run owes its bundle.

    ``deferred`` holds them in memory until :meth:`flush`: Do and the sizer compare the
    bundle with its launch listing once the leaf stops, so the driver writes only after.
    """

    def __init__(self, bundle: Path, leaf: str, *, deferred: bool = False) -> None:
        self.bundle, self.leaf, self.deferred = bundle, leaf, deferred
        self.attempt = 1
        self._rows: list[dict] = []

    def add(self, collector: Collector, *, family: str, model: str, ok: bool) -> None:
        counts = collector.counts
        self._rows.append({
            "leaf": self.leaf,
            "round": len(list(self.bundle.glob("iteration-v*"))) + 1,
            "attempt": self.attempt,
            "family": family,
            "model": ",".join(collector.models) or model or None,
            "ok": ok,
            "measured": counts is not None,
            **(counts or dict.fromkeys(_FIELDS)),
            "at": _dt.datetime.now(_dt.timezone.utc).isoformat(timespec="seconds"),
        })
        if not self.deferred:
            self.flush()

    def flush(self) -> None:
        if not self._rows:
            return
        path = self.bundle / USAGE_LOG
        try:
            if path.is_symlink():  # a leaf's link must not steer the driver's write
                raise OSError("it is a symbolic link")
            with path.open("a", encoding="utf-8") as fh:
                fh.write("".join(json.dumps(r) + "\n" for r in self._rows))
        except OSError as exc:
            print(f"usage: could not record token usage in {path} ({exc})", file=sys.stderr)
        self._rows = []
