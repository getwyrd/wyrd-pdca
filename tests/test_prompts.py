"""Leaf task prompts loaded from files (getwyrd/wyrd-pdca#316)."""
from __future__ import annotations

import re
import shutil
import tempfile
import unittest
from pathlib import Path

from pdca_harness import leaves, prompts
from pdca_harness.config import Config, LeafConfig

ALL = ["act", "advisory", "build", "plan", "plan-advisory", "plan-batch", "plan-revision",
       "publish", "review", "signoff", "signoff-batch", "sizer", "split"]


def _cfg(tmp: Path, extra: str = "") -> Config:
    (tmp / "pdca.toml").write_text(
        '[project]\ndefault_branch = "main"\n'
        '[leaves.builder]\nmode = "stub"\n'
        '[leaves.reviewer]\nmode = "stub"\n'
        '[leaves.publisher]\nmode = "stub"\ninteractive = false\n' + extra,
        encoding="utf-8")
    return Config.load(tmp)


class DefaultFiles(unittest.TestCase):
    def test_every_default_prompt_file_exists_and_parses(self) -> None:
        names = sorted(p.stem for p in prompts.DEFAULT_DIR.glob("*.md"))
        self.assertEqual(names, sorted(ALL))
        for name in ALL:
            p = prompts.load(name)
            self.assertTrue(p.sections["main"], name)
            for section, text in p.sections.items():
                # The doc comment is never sent, and no piece leaks a section marker.
                self.assertNotIn("<!-- section:", text, f"{name}:{section}")
                self.assertFalse(text.startswith("<!--\n"), f"{name}:{section}")

    def test_doc_comment_is_stripped(self) -> None:
        self.assertTrue(prompts.load("publish").sections["main"].startswith(
            "You are the Publish leaf"))

    def test_review_prompt_constant_matches_the_file(self) -> None:
        self.assertEqual(leaves._REVIEW_PROMPT, leaves._review_prompt(None))
        self.assertNotIn("{{", leaves._REVIEW_PROMPT)


class Render(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)

    def _write(self, rel: str, text: str) -> Path:
        path = self.tmp / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
        return path

    def _bundle(self, name: str) -> Path:
        d = self.tmp / name
        self._write(f"{name}/brief.md", "- **Repo + branch target:** example @ main\n")
        return d

    def test_unknown_parameter_is_an_error_not_left_in_the_text(self) -> None:
        cfg = _cfg(self.tmp)
        self._write("prompts/signoff.md", "Hello {{nobody_sets_this}}.\n")
        with self.assertRaisesRegex(prompts.PromptError, "nobody_sets_this"):
            leaves._signoff_prompt(self.tmp / "issue_1", cfg)

    def test_instance_param_reaches_the_prompt(self) -> None:
        cfg = _cfg(self.tmp, '[prompts.params]\nrules = "RULES-SENTINEL"\n')
        self._write("prompts/signoff.md", "Follow {{rules}} for {{bundle_name}}.\n")
        self.assertEqual(leaves._signoff_prompt(self.tmp / "issue_7", cfg),
                         "Follow RULES-SENTINEL for issue_7.")

    def test_instance_param_may_not_shadow_a_driver_value(self) -> None:
        cfg = _cfg(self.tmp, '[prompts.params]\nbundle_name = "x"\n')
        with self.assertRaisesRegex(prompts.PromptError, "bundle_name"):
            leaves._signoff_prompt(self.tmp / "issue_7", cfg)

    def test_override_replaces_only_the_pieces_it_has(self) -> None:
        cfg = _cfg(self.tmp)
        self._write("prompts/publish.md",
                    "MAIN {{issue_id}} [{{trailer_line}}]\n")
        out = leaves._publish_prompt(self._bundle("issue_42"), cfg)
        self.assertTrue(out.startswith("MAIN 42 [The LAST line of commit-msg.txt"))
        self.assertIn("`Fixes #42`", out)  # trailer_line came from the default file

    def test_instance_headless_publish_prompt_self_checks_with_contribcheck(self) -> None:
        # eduralph/pdca-harness#1064: /handoff has no contract for a headless publisher
        # (handoff.contracts() keeps interactive roles only, --check exits 2), so this
        # instance's own override must name contribcheck instead.
        cfg = _cfg(self.tmp, '[prompts.params]\ncontrib_rules = "RULES"\n')
        shipped = Path(__file__).resolve().parents[1] / "prompts" / "publish.headless.md"
        self._write("prompts/publish.headless.md", shipped.read_text(encoding="utf-8"))
        out = leaves._publish_prompt(self._bundle("issue_42"), cfg)
        self.assertIn("./scripts/pdca contribcheck 42", out)
        self.assertNotIn("/handoff issue_42", out)
        self.assertNotIn("with the human", out)

    def test_section_only_override_keeps_the_default_main(self) -> None:
        # PR #317 review: an override holding only a section must not blank `main`.
        cfg = _cfg(self.tmp)
        self._write("prompts/publish.headless.md",
                    "<!-- notes -->\n<!-- section: trailer_line -->\nTRAILER {{trailer}}\n")
        out = leaves._publish_prompt(self._bundle("issue_42"), cfg)
        self.assertTrue(out.startswith("You are the Publish leaf"), out[:80])
        self.assertIn("TRAILER Fixes #42", out)

    def test_advisory_prompts_honour_run_mode_overrides(self) -> None:
        # PR #317 review: the advisory callers must pass their leaf, or a
        # <name>.headless.md override is never looked up.
        cfg = _cfg(self.tmp)
        self._write("prompts/advisory.headless.md", "ADV {{leaf_id}}\n")
        self._write("prompts/plan-advisory.headless.md", "PADV {{leaf_id}}\n")
        headless = LeafConfig(mode="command", interactive=False)
        self.assertTrue(leaves._advisory_prompt({}, "x", "", cfg, headless)
                        .startswith("ADV x"))
        self.assertTrue(leaves._plan_advisory_prompt({}, "y", cfg, headless)
                        .startswith("PADV y"))
        # Without a leaf the mode is unknown, so only <name>.md applies: the default.
        self.assertIn("ADVISORY code reviewer", leaves._advisory_prompt({}, "x", "", cfg))

    def test_mode_specific_override_wins_for_that_mode_only(self) -> None:
        cfg = _cfg(self.tmp)
        self._write("prompts/publish.md", "GENERIC\n")
        self._write("prompts/publish.headless.md", "HEADLESS\n")
        self.assertEqual(leaves._publish_prompt(self._bundle("issue_1"), cfg), "HEADLESS")
        interactive = LeafConfig(mode="command", interactive=True)
        self.assertEqual(prompts.load("publish", cfg, interactive).render(), "GENERIC")

    def test_no_override_dir_gives_the_default(self) -> None:
        cfg = _cfg(self.tmp)
        self.assertEqual(leaves._signoff_prompt(self.tmp / "issue_1", cfg),
                         leaves._signoff_prompt(self.tmp / "issue_1"))

    def test_custom_dir_and_sections(self) -> None:
        cfg = _cfg(self.tmp, '[prompts]\ndir = "my-prompts"\n')
        self._write("my-prompts/split.md",
                    "<!-- notes -->\nS {{band}}\n\n<!-- section: no_signal -->\n\nNONE\n\n")
        p = prompts.load("split", cfg)
        self.assertEqual(p.sections["main"], "S {{band}}")
        self.assertEqual(p.render("no_signal"), "NONE")
        # A section the override leaves out still comes from the default.
        self.assertIn("STARTING POINT", p.render("prior_intro"))

    def test_values_are_not_rescanned(self) -> None:
        p = prompts.Prompt("t", {"main": "a {{x}} b"}, [], {})
        self.assertEqual(p.render(x="{{y}}"), "a {{y}} b")

    def test_parameters_tolerate_inner_spaces(self) -> None:
        p = prompts.Prompt("t", {"main": "{{ x }}"}, [], {})
        self.assertEqual(p.render(x="1"), "1")

    def test_shipped_instance_override_renders(self) -> None:
        # This repo's own prompts/ overrides must fill every placeholder.
        root = Path(__file__).resolve().parents[1]
        for path in (root / "prompts").glob("*.md"):
            name = path.name.split(".")[0]
            text = prompts._parse(path)["main"]
            for key in re.findall(r"\{\{\s*(\w+)\s*\}\}", text):
                self.assertTrue(
                    key in prompts._parse(prompts.DEFAULT_DIR / f"{name}.md")["main"]
                    or key in Config.load(root).prompt_params,
                    f"{path.name}: {{{{{key}}}}} is neither a driver value nor a param")


if __name__ == "__main__":
    unittest.main()
