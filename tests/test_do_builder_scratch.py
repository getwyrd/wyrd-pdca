"""The Do builder's temp folder is its own `do/` under the bundle scratch (#134/#200)."""

import shutil
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from pdca_harness import leaves


class DoScratch(unittest.TestCase):
    def setUp(self) -> None:
        self.tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, self.tmp, ignore_errors=True)

    def _env(self, parent):
        with mock.patch.object(leaves.scratch, "for_bundle", return_value=parent):
            return leaves._do_scratch_env(None, self.tmp / "issue_1")

    def test_the_builder_gets_a_subfolder_not_the_bundle_scratch(self) -> None:
        env = self._env(self.tmp)
        self.assertEqual(env["TMPDIR"], str(self.tmp / "do"))
        self.assertEqual(env["PDCA_SCRATCH"], env["TMPDIR"])

    def test_a_link_left_at_do_is_removed_not_followed(self) -> None:
        elsewhere = self.tmp / "elsewhere"
        elsewhere.mkdir()
        (self.tmp / "do").symlink_to(elsewhere)
        self._env(self.tmp)
        self.assertFalse((self.tmp / "do").is_symlink())
        self.assertTrue((self.tmp / "do").is_dir())

    def test_no_scratch_root_sets_nothing(self) -> None:
        self.assertEqual(self._env(None), {})
