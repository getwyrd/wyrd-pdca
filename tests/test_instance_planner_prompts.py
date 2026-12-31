"""Instance additions to the planner prompt and the brief template."""
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PROMPTS = ("agents/planner.md", ".claude/agents/planner.md")


def text(rel: str) -> str:
    """One line, lower-cased, so re-wrapping never breaks a test."""
    return " ".join((ROOT / rel).read_text(encoding="utf-8").split()).lower()


class PriorArtRecord(unittest.TestCase):
    """getwyrd/wyrd-pdca#399."""

    def test_both_planner_prompts_ask_for_the_record(self):
        for rel in PROMPTS:
            body = text(rel)
            for part in ("every file in scope", "the base commit", "merged history",
                         "open prs, and closed or rejected ones", "what came back"):
                self.assertIn(part, body, f"{rel}: {part}")

    def test_the_search_does_not_stop_at_ghs_list_limits(self):
        for rel in PROMPTS:
            body = text(rel)
            for part in ("changedfiles > (.files | length)", "gh api --paginate",
                         "--limit 100000",
                         "record the search as incomplete"):
                self.assertIn(part, body, f"{rel}: {part}")

    def test_the_brief_field_asks_for_it(self):
        body = text("templates/brief.md.tpl")
        field = body[body.index("- **prior-art check"):body.index("- **disposition hint")]
        for part in ("every file in scope", "base commit", "closed and rejected"):
            self.assertIn(part, field)


class ProtocolLayer(unittest.TestCase):
    """getwyrd/wyrd-pdca#295."""

    def test_both_planner_prompts_ask_which_layer_owns_a_protocol_rule(self):
        for rel in PROMPTS:
            body = text(rel)
            for part in ("exists to serve one wire protocol", "adapter crate",
                         "core and the seam stay protocol-neutral"):
                self.assertIn(part, body, f"{rel}: {part}")

    def test_the_brief_template_has_the_field(self):
        self.assertIn("- **protocol layer:**", text("templates/brief.md.tpl"))


if __name__ == "__main__":
    unittest.main()
