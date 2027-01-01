"""Size backstop on production logic, not the whole patch (getwyrd/wyrd-pdca#275).

  (a) patch.diff bytes/files split into logic and tests by path (test_globs);
  (b) logic >= logic_kb is an oversize reason naming both sizes; tests never count;
  (c) a deleted test file is classified by its old path; a configured test_globs wins;
  (d) the rule is off by default, and an old size-signal.json without logic_bytes is
      "not measured", never "small".

Run from the project root: PYTHONPATH=src python -m unittest discover -s tests
"""

from __future__ import annotations

import shutil
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from pdca_harness import size_budget, size_signal


def _file(path: str, kb: int, *, deleted: bool = False) -> str:
    new = "/dev/null" if deleted else f"b/{path}"
    body = ("+" + "x" * 1023 + "\n") * kb
    return f"diff --git a/{path} b/{path}\n--- a/{path}\n+++ {new}\n@@ -0,0 +1,{kb} @@\n{body}"


class LogicSize(unittest.TestCase):
    def setUp(self) -> None:
        self.d = Path(tempfile.mkdtemp())

    def tearDown(self) -> None:
        shutil.rmtree(self.d, ignore_errors=True)

    def _patch(self, *files: str) -> Path:
        p = self.d / "patch.diff"
        p.write_text("".join(files), encoding="utf-8")
        return p

    @staticmethod
    def _cfg(**t) -> SimpleNamespace:
        return SimpleNamespace(size_signal=t)

    def test_split_by_path(self) -> None:
        p = self._patch(_file("crates/core/src/a.rs", 10), _file("crates/core/tests/t.rs", 30),
                        _file("crates/core/src/x_test.rs", 5))
        out = size_signal.split_bytes(p, size_signal.DEFAULT_TEST_GLOBS)
        self.assertEqual((out["logic_files"], out["test_files"]), (1, 2))
        self.assertAlmostEqual(out["logic_bytes"] / 1024, 10, delta=1)
        self.assertAlmostEqual(out["test_bytes"] / 1024, 35, delta=1)

    def test_logic_over_threshold_fires_tests_never_count(self) -> None:
        self._patch(_file("src/a.rs", 160), _file("tests/t.rs", 400))
        reasons = size_signal.oversize_reasons(size_signal.measure(self.d, self._cfg(logic_kb=150)),
                                               self._cfg(logic_kb=150, patch_kb=0))
        self.assertEqual(len(reasons), 1)
        self.assertIn("production logic is 16", reasons[0])
        self.assertIn("tests 40", reasons[0])

    def test_big_tests_small_logic_does_not_fire(self) -> None:
        self._patch(_file("src/a.rs", 30), _file("tests/t.rs", 600))
        cfg = self._cfg(logic_kb=150, patch_kb=0)
        self.assertEqual(size_signal.oversize_reasons(size_signal.measure(self.d, cfg), cfg), [])

    def test_file_rule_counts_production_files_only(self) -> None:
        self._patch(*[_file(f"src/m{i}.rs", 1) for i in range(15)],
                    *[_file(f"tests/t{i}.rs", 1) for i in range(30)])
        cfg = self._cfg(logic_files=15, patch_files=0)
        reasons = size_signal.oversize_reasons(size_signal.measure(self.d, cfg), cfg)
        self.assertEqual(reasons, ["patch touches 15 production file(s), 30 test file(s) "
                                   "(threshold 15 production files)"])
        self._patch(*[_file(f"src/m{i}.rs", 1) for i in range(14)],
                    *[_file(f"tests/t{i}.rs", 1) for i in range(40)])
        self.assertEqual(size_signal.oversize_reasons(size_signal.measure(self.d, cfg), cfg), [])

    def test_deleted_test_file_counts_as_test(self) -> None:
        p = self._patch(_file("tests/old.rs", 20, deleted=True))
        self.assertEqual(size_signal.split_bytes(p, size_signal.DEFAULT_TEST_GLOBS)["test_files"], 1)

    def test_configured_globs_win(self) -> None:
        self._patch(_file("crates/dst/src/sim.rs", 200))
        default = size_signal.measure(self.d, self._cfg())
        self.assertGreater(default["logic_bytes"], 0)
        custom = size_signal.measure(self.d, self._cfg(test_globs=["crates/dst/*"]))
        self.assertEqual(custom["logic_bytes"], 0)

    def test_documents_are_not_logic(self) -> None:
        # getwyrd/wyrd-pdca#310: a long-line document must not read as production logic.
        self._patch(_file("src/a.rs", 30), _file("docs/architecture.md", 200),
                    *[_file(f"docs/d{i}.md", 1) for i in range(20)],
                    _file("tests/fixtures/x.md", 5))
        cfg = self._cfg(logic_kb=150, logic_files=15, patch_kb=0, patch_files=0,
                        doc_globs=["*.md"])
        sig = size_signal.measure(self.d, cfg)
        self.assertEqual((sig["logic_files"], sig["doc_files"], sig["test_files"]), (1, 21, 1))
        self.assertAlmostEqual(sig["doc_bytes"] / 1024, 220, delta=5)
        self.assertEqual(size_signal.oversize_reasons(sig, cfg), [])

    def test_git_quoted_paths_are_classified(self) -> None:
        # getwyrd/wyrd-pdca#421: core.quotePath quotes a non-ASCII name.
        quoted = ('diff --git "a/docs/caf\\303\\251.md" "b/docs/caf\\303\\251.md"\n+x\n'
                  'diff --git a/docs/old.md "b/tests/caf\\303\\251.rs"\n+x\n')
        out = size_signal.split_bytes(self._patch(quoted), size_signal.DEFAULT_TEST_GLOBS,
                                      ("*.md",))
        self.assertEqual((out["logic_files"], out["test_files"], out["doc_files"]), (0, 1, 1))

    def test_documents_count_unless_configured(self) -> None:
        self._patch(_file("docs/a.md", 20))
        self.assertEqual(size_signal.measure(self.d, self._cfg())["logic_files"], 1)

    def test_sizer_prompt_names_the_document_globs(self) -> None:
        clause = size_budget.prompt_clause(self._cfg(logic_kb=150, doc_globs=["*.md"]))
        self.assertIn("Documents (*.md) do not count either.", clause)
        self.assertNotIn("Documents (", size_budget.prompt_clause(self._cfg(logic_kb=150)))

    def test_off_by_default_and_old_signal_not_measured(self) -> None:
        self._patch(_file("src/a.rs", 300))
        sig = size_signal.measure(self.d)
        self.assertNotIn("production logic", " ".join(
            size_signal.oversize_reasons(sig, self._cfg(patch_kb=0))))
        old = {"patch_bytes": 300 * 1024, "patch_files": 1}
        self.assertEqual(size_signal.oversize_reasons(old, self._cfg(logic_kb=150, patch_kb=0)), [])


if __name__ == "__main__":
    unittest.main()
