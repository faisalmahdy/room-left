"""Exercise profile isolation with synthetic CLI processes and temporary homes."""
import contextlib
import io
import json
import os
from pathlib import Path
from subprocess import CompletedProcess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
import accounts
import check
import server


class Accounts(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.home = Path(temp.name).resolve()
        self.state = self.home / ".local/state/room-left"
        self.state.mkdir(parents=True)
        self.work = self.state / "codex/work"
        self.main = self.home / ".codex"
        self.main.mkdir()
        for override in [patch.object(Path, "home", return_value=self.home),
                         patch.dict(os.environ, {"CODEX_HOME": str(self.main),
                                                 "OPENAI_API_KEY": "secret",
                                                 "CODEX_ACCESS_TOKEN": "secret"})]:
            override.start()
            self.addCleanup(override.stop)

    def change(self, *args):
        return accounts.change(self.state, accounts.parse(args))

    def test_dates_follow_account_ids_and_do_not_restart_or_trigger_checks(self):
        with patch.object(accounts, "signed_in"):
            self.change("add", "work-1", "Office")
            self.change("add", "work-1", "Studio", "--provider", "claude")
        data = server.Readings(list(check.COMMANDS), self.state, automatic=False)
        self.assertEqual(json.loads(data.payload())["subscriptions"], {})
        with patch.object(check, "collect") as read, patch.object(accounts.subprocess, "run") as run, \
                contextlib.redirect_stdout(io.StringIO()):
            for provider in check.COMMANDS:
                self.assertFalse(self.change("set-date", provider, "monthly", "2027-01-31"))
            self.assertFalse(self.change("set-date", "codex-work-1", "ends", "2028-02-29"))
            expected = {key: {"kind": "monthly", "date": "2027-01-31"} for key in check.COMMANDS}
            expected["codex-work-1"] = {"kind": "ends", "date": "2028-02-29"}
            self.assertEqual(json.loads(data.payload())["subscriptions"], expected)
            self.change("rename", "work-1", "Business")
            enabled = server.Readings(["codex"], self.state, automatic=False)
            self.assertEqual(json.loads(enabled.payload())["subscriptions"],
                             {key: expected[key] for key in ("codex", "codex-work-1")})
            self.assertFalse(self.change("clear-date", "codex"))
            self.assertFalse(self.change("clear-date", "codex"))
            read.assert_not_called()
            run.assert_not_called()
        self.change("remove", "work-1")
        with patch.object(accounts, "signed_in"):
            self.change("add", "work-1", "Another")
        self.assertEqual(json.loads(server.Readings(["codex"], self.state).payload())["subscriptions"], {})

    def test_invalid_account_and_date_inputs_leave_other_settings_untouched(self):
        with contextlib.redirect_stdout(io.StringIO()):
            self.change("set-date", "higgsfield", "ends", "2000-02-29")
            self.change("set-date", "grok", "monthly", "2199-12-31")
        service = server.Readings(["grok", "higgsfield"], self.state, automatic=False)
        original = service.payload()
        for bad in ("1999-12-31", "2200-01-01", "2027-02-29", "2028-04-31", "2028-1-1",
                    "20280101", "2028-W05-4", "2028-01-01T00:00:00Z", ""):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                self.change("set-date", "higgsfield", "monthly", bad)
        for unknown in ("missing", "codex-default", "grok-", "claude-work", "higgsfield-work",
                        "codex-../path", "../codex"):
            with self.subTest(unknown=unknown), self.assertRaises(ValueError):
                self.change("set-date", unknown, "ends", "2028-01-01")
            with self.assertRaises(ValueError):
                self.change("clear-date", unknown)
        with patch.object(os, "replace", side_effect=OSError()), self.assertRaises(OSError):
            self.change("set-date", "grok", "ends", "2028-01-01")
        self.assertEqual(service.payload(), original)
        self.assertEqual(len(list(self.state.iterdir())), 2)
        path = self.state / "grok.subscription"
        if os.name == "posix":
            self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        for raw in (b"weekly 2028-01-01", b"ends 2028-01-01 private", b"monthly 2027-02-29",
                    b"private" * 20, b"\xff"):
            path.write_bytes(raw)
            self.assertEqual(json.loads(service.payload())["subscriptions"],
                             {"higgsfield": {"kind": "ends", "date": "2000-02-29"}})

    def test_existing_codex_slots_survive_other_providers_and_share_one_limit(self):
        self.work.mkdir(parents=True)
        old = {"default": {"label": "Personal"}, "work": {"label": "Work", "home": str(self.work)}}
        legacy = self.state / "codex-accounts.json"
        legacy.write_text(json.dumps(old))
        original = legacy.read_bytes()
        with patch.object(accounts, "signed_in") as login:
            for provider in ("claude", "grok", "antigravity"):
                self.change("add", "work", "Work", "--provider", provider)
                self.change("--provider", provider, "rename", "default", "Main")
            with self.assertRaisesRegex(ValueError, "four additional"):
                self.change("add", "fifth")
            self.assertEqual(login.call_count, 3)
            self.change("rename", "work", "Studio", "--provider", "claude")
            self.change("login", "work", "--provider", "claude")
            login.assert_called_with(self.state / "claude/work", provider="claude", login=True)
            with contextlib.redirect_stdout(io.StringIO()) as listed:
                self.change("list", "--provider", "claude")
            self.assertEqual(listed.getvalue(), "default  Main\nwork  Studio\n")
            self.assertEqual(legacy.read_bytes(), original)
            self.assertEqual(accounts.load(self.state), old)
            data = server.Readings(list(check.COMMANDS), self.state)
            with patch.object(check, "collect", return_value={"error": "signed_out"}) as collect:
                for provider in accounts.NAMES:
                    data.update(provider + "-work")
                    collect.assert_called_with(provider, home=self.state / provider / "work")
            packet = json.loads(data.payload())
            self.assertEqual(packet["version"], 1)
            self.assertEqual(len(packet["providers"]), 9)
            self.assertEqual(packet["providers"]["higgsfield"], {"error": "pending"})
            self.assertEqual(packet["providers"]["codex-work"]["label"], "Work")
            self.assertEqual(packet["providers"]["claude-work"],
                             {"label": "Studio", "error": "signed_out"})
            self.assertNotIn(self.home.name, data.payload().decode())
            self.change("remove", "work", "--provider", "claude")
            self.assertTrue((self.state / "claude/work").is_dir())
            self.change("add", "school", "--provider", "grok")
            disabled = server.Readings(["claude", "codex"], self.state)
            self.assertEqual(set(disabled.rows), {"claude", "codex", "codex-work"})

    def test_provider_logins_have_distinct_environments_and_no_ambient_accounts(self):
        secrets = {key: "secret" for key in (
            "ANTHROPIC_API_KEY", "CLAUDE_CODE_OAUTH_TOKEN", "ANTHROPIC_AUTH_TOKEN",
            "XAI_API_KEY", "GROK_API_KEY", "GROK_TOKEN", "GOOGLE_API_KEY", "GOOGLE_APPLICATION_CREDENTIALS",
            "GEMINI_API_KEY", "CLOUDSDK_CONFIG", "AGY_TOKEN", "OPENAI_API_KEY", "CODEX_ACCESS_TOKEN",
            "GROK_HOME", "CLAUDE_CONFIG_DIR", "XDG_CONFIG_HOME", "XDG_DATA_HOME", "XDG_CACHE_HOME",
        )}
        with patch.dict(os.environ, secrets), \
                patch.object(accounts.shutil, "which", side_effect=lambda exe: "/mock/" + exe), \
                patch.object(accounts.subprocess, "run") as run:
            run.return_value.returncode = 0
            for provider in accounts.NAMES:
                home = self.state / provider / "work"
                with self.subTest(provider=provider):
                    if provider == "grok":
                        home.mkdir(parents=True)
                        (home / "auth.json").write_text("opaque fake")
                    elif provider == "antigravity":
                        run.side_effect = [CompletedProcess([], 0, b"1.5.16\n"),
                                           CompletedProcess([], 1, b"Not logged in"),
                                           CompletedProcess([], 0), CompletedProcess([], 0)]
                    self.change("add", "work", "--provider", provider)
                    cli = "/mock/" + check.COMMANDS[provider][0]
                    commands = [call.args[0] for call in run.call_args_list]
                    expected = {"claude": [[cli, "auth", "login"], [cli, "auth", "status"]],
                                "codex": [[cli, "login", "--device-auth"], [cli, "login", "status"]],
                                "grok": [[cli, "login", "--device-auth"]],
                                "antigravity": [[cli, "--version"], [cli, "login", "--status"],
                                                [cli, "login", "--no-browser"], [cli, "login", "--status"]]}
                    self.assertEqual(commands, expected[provider])
                    env = check.environment(home, provider)
                    self.assertNotIn("secret", env.values())
                    self.assertEqual(env["HOME"], str(home))
                    for call in run.call_args_list:
                        self.assertEqual(call.kwargs["env"], env)
                    if provider != "antigravity":
                        self.assertEqual(env[check.PROFILE_VARS[provider]], str(home))
                    else:
                        self.assertEqual(env["AGY_CLI_FORCE_FILE_TOKEN_STORAGE"], "1")
                        self.assertEqual(env["AGY_ACP_FORCE_FILE_STORAGE"], "1")
                        for key in ("XDG_CONFIG_HOME", "XDG_CACHE_HOME", "XDG_DATA_HOME"):
                            self.assertTrue(Path(env[key]).is_relative_to(home))
                run.reset_mock()

    def test_antigravity_requires_supported_version_and_empty_new_profile(self):
        with patch.object(check.shutil, "which", return_value="/mock/agy"), \
                patch.object(check.subprocess, "run") as run:
            for version in [b"1.5.15", b"1.4.90", b"unrecognized"]:
                run.return_value = CompletedProcess([], 0, version)
                with self.assertRaisesRegex(ValueError, "1.5.16"):
                    self.change("add", "work", "--provider", "antigravity")
                self.assertEqual(check.collect("antigravity", home=self.state / "antigravity/work"),
                                 {"error": "failed"})
                self.assertEqual([c.args[0][1:] for c in run.call_args_list], [["--version"]] * 2)
                run.reset_mock()
            for status in [CompletedProcess([], 0, b"signed in as private@example.test"),
                           CompletedProcess([], 1, b"unknown failure")]:
                run.side_effect = [CompletedProcess([], 0, b"1.5.30"), status]
                with self.assertRaisesRegex(ValueError, "empty Antigravity profile"):
                    self.change("add", "work", "--provider", "antigravity")
                self.assertEqual(run.call_count, 2)
                run.reset_mock()
            self.assertEqual(accounts.load(self.state, "antigravity"), {})

    def test_grok_missing_auth_and_removed_profiles_cannot_fall_back(self):
        with patch.object(check.shutil, "which", return_value="/mock/grok"), \
                patch.object(check.subprocess, "run", return_value=CompletedProcess([], 0)), \
                patch.object(check, "_run") as run:
            with self.assertRaisesRegex(ValueError, "confirm"):
                self.change("add", "work", "--provider", "grok")
            home = self.state / "grok/work"
            self.assertEqual(check.collect("grok", home=home), {"error": "signed_out"})
            if os.name == "posix":
                (home / "auth.json").symlink_to(self.main / "auth.json")
                with self.assertRaisesRegex(ValueError, "redirects"):
                    self.change("add", "work", "--provider", "grok")
                self.assertEqual(check.collect("grok", home=home), {"error": "signed_out"})
            for provider in accounts.NAMES:
                self.assertEqual(check.collect(provider, home=self.state / provider / "removed"),
                                 {"error": "signed_out"})
                if provider != "codex":
                    with self.assertRaisesRegex(ValueError, "Only Codex"):
                        self.change("add", "import", "--home", str(home), "--provider", provider)
            run.assert_not_called()

    def test_spent_pause_stays_with_the_selected_slot(self):
        with patch.object(accounts, "signed_in"):
            self.change("add", "work", "--provider", "claude")
        with patch.object(check, "collect", side_effect=[{"error": "spent"}, {"usage": {}}]) as read:
            service = server.Readings(["claude"], self.state)
            self.assertEqual(service.update("claude-work"), "spent")
            reloaded = server.Readings(["claude"], self.state)
            self.assertEqual(reloaded.update("claude-work"), "spent")
            self.assertIsNone(reloaded.update("claude"))
            self.assertEqual(read.call_count, 2)
            self.assertTrue((self.state / "claude-work.paused").exists())
            self.assertFalse((self.state / "claude.paused").exists())

    def test_device_login_is_scoped_and_existing_home_is_never_signed_out(self):
        external = self.home / "existing Codex"
        external.mkdir()
        with patch.object(accounts.shutil, "which", return_value="/mock/codex"), \
                patch.object(accounts.subprocess, "run") as run:
            run.return_value.returncode = 0
            self.change("add", "work", "Design team")
            self.assertEqual([c.args[0] for c in run.call_args_list], [
                ["/mock/codex", "login", "--device-auth"], ["/mock/codex", "login", "status"],
            ])
            for call in run.call_args_list:
                env = call.kwargs["env"]
                self.assertEqual(env["CODEX_HOME"], str(self.work))
                self.assertNotIn("OPENAI_API_KEY", env)
                self.assertNotIn("CODEX_ACCESS_TOKEN", env)
            self.assertEqual(os.environ["CODEX_HOME"], str(self.main))
            self.change("login", "work")
            run.reset_mock()
            self.change("add", "school", "School", "--home", str(external))
            self.assertEqual(run.call_count, 1)
            self.assertEqual(run.call_args.args[0][-1], "status")
            self.assertEqual(run.call_args.kwargs["env"]["CODEX_HOME"], str(external))
            with self.assertRaises(ValueError):
                self.change("login", "school")
            self.change("rename", "work", "Studio")
            with contextlib.redirect_stdout(io.StringIO()) as text:
                self.assertFalse(self.change("list"))
            self.assertIn("work  Studio", text.getvalue())
            self.assertNotIn(str(self.home), text.getvalue())
            self.change("remove", "school")
            self.change("remove", "work")
            self.assertEqual(run.call_count, 1)
            self.assertTrue(self.work.is_dir())
            self.assertTrue(external.is_dir())
            self.assertEqual(accounts.load(self.state), {})

    def test_failed_login_does_not_publish_or_change_default(self):
        with patch.object(accounts.shutil, "which", return_value="/mock/codex"), \
                patch.object(accounts.subprocess, "run") as run:
            run.return_value.returncode = 1
            with self.assertRaises(ValueError):
                self.change("add", "work")
        self.assertEqual(accounts.load(self.state), {})
        self.assertEqual(server.Readings(["codex"], self.state).rows, {"codex": {"error": "pending"}})

    def test_invalid_slots_labels_and_homes_cannot_start_commands(self):
        with patch.object(accounts, "signed_in") as sign_in:
            for args in [("add", "../dir"), ("add", "account@example.test"),
                         ("add", "default"), ("remove", "default"), ("login", "default"),
                         ("add", "a", "name@example.test"), ("add", "a", "x" * 25),
                         ("add", "a", "path/secret"), ("add", "a", "   "),
                         ("add", "a", "ab\ncd"), ("add", "a", "abc\u202eabc"),
                         ("add", "a", "--home", str(self.main)),
                         ("add", "a", "--home", str(self.home.parent)),
                         ("add", "a", "--home", "relative")]:
                with self.subTest(args=args), self.assertRaises(ValueError):
                    self.change(*args)
            sign_in.assert_not_called()
            self.change("rename", "default", "Personal")
            self.change("add", "work", "Work")
            for args in [("add", "work"), ("add", "a", "WoRk"),
                         ("add", "a", "--home", str(self.work))]:
                with self.assertRaises(ValueError):
                    self.change(*args)
            for n in range(3):
                self.change("add", "other" + str(n))
            with self.assertRaises(ValueError):
                self.change("add", "fifth")
            self.assertEqual(sign_in.call_count, 4)

    def test_distinct_cached_reports_and_safe_errors(self):
        with patch.object(accounts, "signed_in"):
            self.change("rename", "default", "Personal")
            self.change("add", "work", "Studio")
        data = server.Readings(["codex", "claude"], self.state)
        self.assertEqual(json.loads(data.payload())["providers"]["codex-work"],
                         {"label": "Studio", "error": "pending"})
        script = r"""
import json, os
assert not os.environ.get("OPENAI_API_KEY") and not os.environ.get("CODEX_ACCESS_TOKEN")
assert json.loads(input())["method"] == "initialize"
print('{"id": 1, "result": {}}', flush=True)
assert json.loads(input())["method"] == "initialized"
assert json.loads(input())["method"] == "account/rateLimits/read"
value = 15 if os.path.basename(os.environ["CODEX_HOME"]) == "work" else 82
print(json.dumps({"id": 2, "result": {"email": "private@example.test", "accountId": "secret",
      "rateLimits": {"primary": {"usedPercent": value}, "credits": {"balance": str(value)}}}}),
      flush=True)
input()
"""
        with patch.dict(check.COMMANDS, {"codex": (sys.executable, "-I", "-c", script)}):
            for name in ("codex", "codex-work"):
                self.assertIsNone(data.update(name))
            packet = data.payload().decode()
            rows = json.loads(packet)["providers"]
            self.assertEqual(rows["codex"]["label"], "Personal")
            self.assertEqual(rows["codex-work"]["label"], "Studio")
            for name, used in [("codex", 82), ("codex-work", 15)]:
                limits = rows[name]["report"]["result"]["rateLimits"]
                self.assertEqual(limits["primary"]["usedPercent"], used)
                self.assertEqual(limits["credits"]["balance"], str(used))
            for detail in ("secret", "private", "example.test", "home", self.home.name):
                self.assertNotIn(detail, packet)
            self.work.rmdir()
            with patch.object(check, "_run") as execute:
                self.assertEqual(data.update("codex-work"), "signed_out")
                execute.assert_not_called()
            after = json.loads(data.payload())["providers"]
            self.assertEqual(after["codex"], rows["codex"])
            self.assertEqual(after["codex-work"], {"label": "Studio", "error": "signed_out"})
        self.assertEqual(list(server.Readings(["claude"], self.state).rows), ["claude"])
        self.change("remove", "work")
        self.assertEqual(list(server.Readings(["codex"], self.state).rows), ["codex"])

    def test_invalid_profile_configuration_never_becomes_a_command(self):
        (self.state / accounts.CONFIG).write_text('{"../invalid": {"label":"private"}}')
        with contextlib.redirect_stderr(io.StringIO()) as error, \
                patch.object(check, "collect") as collect:
            data = server.Readings(["codex", "grok"], self.state)
            self.assertEqual(list(data.rows), ["codex", "grok"])
            self.assertNotIn("private", error.getvalue())
            collect.assert_not_called()
