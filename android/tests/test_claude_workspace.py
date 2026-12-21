"""Exercise provider working directories without starting signed-in tools."""
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
import check


class ClaudeWorkspaceTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.home = Path(tmp.name).resolve()
        self.work = self.home / ".local/state/room-left/claude-work"
        for override in (patch.object(Path, "home", return_value=self.home),
                         patch.object(check.shutil, "which", return_value=sys.executable)):
            override.start()
            self.addCleanup(override.stop)

    def test_checks_reuse_one_private_path_and_leave_old_projects_alone(self):
        old = self.home / ".claude/projects/-tmp-roomleft-old"
        old.mkdir(parents=True)
        with patch.object(check, "_run", return_value={"usage": {}}) as run:
            for _ in range(3):
                self.assertEqual(check.collect("claude"), {"usage": {}})
                self.assertEqual(Path(run.call_args.args[2]), self.work)
                self.assertTrue(self.work.is_dir())
        if os.name == "posix":
            self.assertEqual(self.work.stat().st_mode & 0o077, 0)
        self.assertTrue(old.is_dir())

    def test_other_providers_still_get_disposable_workspaces(self):
        with patch.object(check, "_run", return_value={"usage": {}}) as run:
            for provider in ("codex", "grok", "antigravity"):
                self.assertEqual(check.collect(provider), {"usage": {}})
                self.assertFalse(Path(run.call_args.args[2]).exists())
        self.assertFalse(self.work.exists())

    def test_invalid_workspace_never_falls_back_to_a_fresh_project(self):
        self.work.parent.mkdir(parents=True)
        self.work.touch()
        with patch.object(check, "_run") as run:
            self.assertEqual(check.collect("claude"), {"error": "failed"})
            run.assert_not_called()

    @unittest.skipUnless(os.name == "posix", "Linux service permissions")
    def test_refuse_shared_and_redirected_workspace(self):
        self.work.mkdir(parents=True)
        self.work.chmod(0o755)
        with patch.object(check, "_run") as run:
            self.assertEqual(check.collect("claude"), {"error": "failed"})
            self.work.rmdir()
            self.work.symlink_to(self.home, target_is_directory=True)
            self.assertEqual(check.collect("claude"), {"error": "failed"})
            run.assert_not_called()
