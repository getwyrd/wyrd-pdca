"""Token usage per leaf attempt lands in ``<bundle>/usage.jsonl`` (#1207)."""
from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))

from pdca_harness import leaves, usage  # noqa: E402
from pdca_harness.config import LeafConfig  # noqa: E402

CLAUDE_RESULT = {
    "type": "result",
    "usage": {"input_tokens": 1, "output_tokens": 2},
    "modelUsage": {
        "claude-a": {"inputTokens": 4, "cacheReadInputTokens": 100,
                     "cacheCreationInputTokens": 10, "outputTokens": 20},
        "claude-b": {"inputTokens": 1, "cacheReadInputTokens": 5,
                     "cacheCreationInputTokens": 0, "outputTokens": 2},
    },
}


def _leaf(events: list[dict], rc: int = 0) -> LeafConfig:
    """A claude-family leaf whose process prints ``events`` and exits ``rc``."""
    script = (f"import sys; sys.stdin.read(); print({chr(10).join(map(json.dumps, events))!r});"
              f" sys.exit({rc})")
    return LeafConfig(mode="command", family="claude", interactive=False,
                      argv=[sys.executable, "-c", script])


class UsageTest(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.d = Path(tmp.name)

    def rows(self) -> list[dict]:
        return [json.loads(line)
                for line in (self.d / usage.USAGE_LOG).read_text().splitlines()]

    def run_leaf(self, leaf: LeafConfig):
        return leaves._invoke_leaf_resilient(
            leaf, self.d, "task", error_log=self.d / "check-review.error.log",
            attempts=1, stream_json=True)

    def test_claude_result_is_summed_over_its_models(self):
        self.assertIsNone(self.run_leaf(_leaf([CLAUDE_RESULT])))
        [row] = self.rows()
        self.assertEqual(
            (row["leaf"], row["round"], row["attempt"], row["ok"], row["measured"]),
            ("check-review", 1, 1, True, True))
        self.assertEqual(
            [row[k] for k in usage._FIELDS], [5, 105, 10, 22])
        self.assertEqual(row["model"], "claude-a,claude-b")

    def test_rows_accumulate_across_rounds(self):
        self.run_leaf(_leaf([CLAUDE_RESULT]))
        (self.d / "iteration-v1").mkdir()
        self.run_leaf(_leaf([CLAUDE_RESULT]))
        self.assertEqual([r["round"] for r in self.rows()], [1, 2])

    def test_no_report_is_not_measured_never_zero(self):
        self.assertIsNotNone(self.run_leaf(_leaf([{"type": "assistant"}], rc=1)))
        [row] = self.rows()
        self.assertEqual((row["ok"], row["measured"]), (False, False))
        self.assertEqual([row[k] for k in usage._FIELDS], [None] * 4)

    def test_codex_turns_add_up_and_cached_input_is_split_out(self):
        c = usage.Collector()
        for _ in range(2):
            c({"type": "turn.completed", "usage": {
                "input_tokens": 100, "cached_input_tokens": 80, "output_tokens": 7}})
        self.assertEqual(c.counts, {"input_tokens": 40, "cache_read_tokens": 160,
                                    "cache_write_tokens": None, "output_tokens": 14})

    def test_deferred_log_writes_only_on_flush(self):
        log = usage.Log(self.d, "build", deferred=True)
        leaves._invoke(_leaf([CLAUDE_RESULT]), self.d, "task", stream_json=True,
                       usage_log=log)
        self.assertFalse((self.d / usage.USAGE_LOG).exists())
        log.flush()
        self.assertEqual([r["leaf"] for r in self.rows()], ["build"])

    def test_a_linked_log_is_not_followed_and_does_not_fail_the_leaf(self):
        target = self.d / "elsewhere"
        target.write_text("")
        (self.d / usage.USAGE_LOG).symlink_to(target)
        self.assertIsNone(self.run_leaf(_leaf([CLAUDE_RESULT])))
        self.assertEqual(target.read_text(), "")


if __name__ == "__main__":
    unittest.main()
