"""Exercise the Linux installer with fake Tailscale and user services only."""
import contextlib
import io
import os
from pathlib import Path
import tempfile
import types
import unittest
from unittest.mock import patch


script = Path(__file__).resolve().parents[1] / "server/install.sh"
installer = types.ModuleType("installer")
exec(compile(script.read_text().split("<<'PY'\n", 1)[1].rsplit("\nPY", 1)[0],
             str(script), "exec"), installer.__dict__)

ADDRESS = "phone.example.ts.net:8443"
OWNER = "room@example.test"
STATUS = {
    "BackendState": "Running",
    "Self": {"UserID": 7, "Online": True, "DNSName": "phone.example.ts.net."},
    "User": {"7": {"LoginName": OWNER}},
}
ROUTE = {"TCP": {"8443": {"HTTPS": True}},
         "Web": {ADDRESS: {"Handlers": {"/": {"Proxy": installer.TARGET}}}}}


class Install(unittest.TestCase):
    def test_higgsfield_is_explicit_for_first_setup_and_upgrades(self):
        with patch.object(installer.sys, "platform", "linux"), \
                patch.object(installer.os, "geteuid", return_value=1000, create=True), \
                patch.object(installer, "install") as install, \
                patch.object(installer, "upgrade") as upgrade, \
                contextlib.redirect_stderr(io.StringIO()):
            argv = ["-", str(script)]
            with patch.object(installer.sys, "argv", argv + ["--providers", "grok,higgsfield"]):
                installer.main()
                install.assert_called_once_with(script.parent, Path.home(), "grok,higgsfield", refresh=None)
            with patch.object(installer.sys, "argv", argv + ["--upgrade", "--enable-higgsfield"]):
                installer.main()
                upgrade.assert_called_once_with(script.parent, Path.home(), enable_higgsfield=True, refresh=None)
            for invalid in (["--devices-only", "--enable-higgsfield"],
                            ["--providers", "codex", "--enable-higgsfield"],
                            ["--providers", "higgsfield,higgsfield"]):
                with patch.object(installer.sys, "argv", argv + invalid), self.assertRaises(SystemExit):
                    installer.main()
            self.assertEqual((install.call_count, upgrade.call_count), (1, 1))

    def test_higgsfield_upgrade_is_private_atomic_and_idempotent(self):
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(installer, "run", return_value="active") as command, \
                patch.object(installer, "wait_ready") as ready, \
                contextlib.redirect_stdout(io.StringIO()) as output:
            home = Path(tmp)
            root = home / ".local/share/room-left"
            root.mkdir(parents=True)
            unit = home / ".config/systemd/user" / installer.UNIT
            unit.parent.mkdir(parents=True)
            unit.write_bytes(installer.SERVICE.encode())
            env = root / "service.env"
            original = (installer.environment(OWNER, "grok,codex", "/usr/bin:/custom dir")
                        + b"# preserve this line\r\nEXTRA=private")
            env.write_bytes(original)
            (root / "check.py").write_bytes(b"# original")
            ready.side_effect = SystemExit("failed")
            with self.assertRaisesRegex(SystemExit, "Restored"):
                installer.upgrade(script.parent, home, enable_higgsfield=True)
            self.assertEqual(env.read_bytes(), original)
            self.assertEqual((root / "check.py").read_bytes(), b"# original")
            self.assertFalse((root / "server.py").exists())
            ready.side_effect = None
            command.reset_mock()
            for _ in range(2):
                installer.upgrade(script.parent, home, enable_higgsfield=True)
                self.assertEqual(env.read_bytes(), original.replace(b"grok,codex", b"grok,codex,higgsfield"))
            self.assertEqual(unit.read_bytes(), installer.SERVICE.encode())
            backups = list(root.glob("before-upgrade-*"))
            self.assertEqual(len(backups), 2)
            for saved in backups:
                self.assertEqual((saved / "service.env").read_bytes(), original)
                self.assertEqual((saved / "check.py").read_bytes(), b"# original")
                if os.name == "posix":
                    self.assertEqual((saved / "service.env").stat().st_mode & 0o077, 0)
                    self.assertEqual(saved.stat().st_mode & 0o077, 0)
            self.assertNotIn(OWNER, output.getvalue())
            self.assertNotIn("EXTRA=private", output.getvalue())
            self.assertEqual([c.args[2] for c in command.call_args_list], ["show", "restart", "show"])
            self.assertTrue(all(c.args[:2] == ("systemctl", "--user") for c in command.call_args_list))

    def test_higgsfield_upgrade_rejects_devices_only_or_ambiguous_settings(self):
        for content in (b"", b"ROOMLEFT_PROVIDERS=none\n", b"ROOMLEFT_PROVIDERS=grok,grok",
                        b"ROOMLEFT_PROVIDERS=unknown", b"ROOMLEFT_PROVIDERS=none,higgsfield",
                        b"ROOMLEFT_PROVIDERS=codex\n ROOMLEFT_PROVIDERS=none\n"):
            with self.assertRaises(SystemExit):
                installer.with_higgsfield(content)
        for end in (b"", b"\r\n", b"\n"):
            self.assertEqual(installer.with_higgsfield(b"ROOMLEFT_PROVIDERS=grok" + end),
                             b"ROOMLEFT_PROVIDERS=grok,higgsfield" + end)

    def test_devices_only_uses_no_providers(self):
        with patch.object(installer.sys, "argv", ["-", str(script), "--devices-only"]), \
                patch.object(installer.sys, "platform", "linux"), \
                patch.object(installer.os, "geteuid", return_value=1000, create=True), \
                patch.object(installer, "install") as install:
            installer.main()
            install.assert_called_once_with(script.parent, Path.home(), "none", refresh=None)

    def test_refresh_flags_are_exclusive(self):
        with patch.object(installer.sys, "platform", "linux"), \
                patch.object(installer.os, "geteuid", return_value=1000, create=True), \
                patch.object(installer, "install") as install, \
                patch.object(installer, "upgrade") as upgrade, \
                contextlib.redirect_stderr(io.StringIO()):
            argv = ["-", str(script)]
            with patch.object(installer.sys, "argv", argv + ["--providers", "codex", "--automatic"]):
                installer.main()
                install.assert_called_once_with(script.parent, Path.home(), "codex", refresh="automatic")
            with patch.object(installer.sys, "argv", argv + ["--upgrade", "--manual"]):
                installer.main()
                upgrade.assert_called_once_with(script.parent, Path.home(), enable_higgsfield=False, refresh="manual")
            with patch.object(installer.sys, "argv", argv + ["--upgrade", "--manual", "--automatic"]), \
                    self.assertRaises(SystemExit):
                installer.main()

    def test_switch_modes_without_changes_to_code_accounts_route_or_unit(self):
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(installer, "run", return_value="active") as command, \
                patch.object(installer, "wait_ready") as ready, \
                contextlib.redirect_stdout(io.StringIO()):
            home = Path(tmp)
            root = home / ".local/share/room-left"
            root.mkdir(parents=True)
            unit = home / ".config/systemd/user" / installer.UNIT
            unit.parent.mkdir(parents=True)
            unit.write_bytes(installer.SERVICE.encode() + b"# retained\n")
            env = root / "service.env"
            env.write_bytes(b"ROOMLEFT_PROVIDERS=codex\n# retained\n")
            for name in installer.SOURCES:
                (root / name).write_bytes((script.parent / name).read_bytes())
            path = root / "refresh-mode"
            installer.upgrade(script.parent, home)
            self.assertFalse(path.exists())  # Existing 0.3.1 schedule.
            ready.assert_not_called()
            installer.upgrade(script.parent, home, refresh="manual")
            self.assertEqual(path.read_bytes(), b"manual\n")
            if os.name == "posix":
                self.assertEqual(path.stat().st_mode & 0o077, 0)
            for refresh in (None, "manual"):
                installer.upgrade(script.parent, home, refresh=refresh)
                self.assertEqual(path.read_bytes(), b"manual\n")
            self.assertEqual(ready.call_count, 1)
            ready.side_effect = SystemExit("failed")
            with self.assertRaisesRegex(SystemExit, "Restored"):
                installer.upgrade(script.parent, home, refresh="automatic")
            self.assertEqual(path.read_bytes(), b"manual\n")
            ready.side_effect = None
            installer.upgrade(script.parent, home, refresh="automatic")
            self.assertEqual(path.read_bytes(), b"automatic\n")
            self.assertEqual(unit.read_bytes(), installer.SERVICE.encode() + b"# retained\n")
            self.assertEqual(env.read_bytes(), b"ROOMLEFT_PROVIDERS=codex\n# retained\n")
            self.assertTrue(all(c.args[:2] == ("systemctl", "--user") for c in command.call_args_list))

    def test_upgrade_preserves_provider_settings_and_routes_and_rolls_back(self):
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(installer, "run", return_value="active") as command, \
                patch.object(installer, "wait_ready") as ready, \
                contextlib.redirect_stdout(io.StringIO()) as output:
            home = Path(tmp)
            root = home / ".local/share/room-left"
            unit = home / ".config/systemd/user" / installer.UNIT
            with self.assertRaises(SystemExit):
                installer.upgrade(script.parent, home)
            command.assert_not_called()
            root.mkdir(parents=True)
            unit.parent.mkdir(parents=True)
            unit.write_text(installer.SERVICE)
            env = installer.environment(OWNER, "grok,codex", "/usr/bin:/custom")
            (root / "service.env").write_bytes(env)
            for name in ("server.py", "check.py"):
                (root / name).write_text("# Previous version")
            ready.side_effect = SystemExit("failed")
            with self.assertRaisesRegex(SystemExit, "Restored"):
                installer.upgrade(script.parent, home)
            self.assertEqual((root / "server.py").read_text(), "# Previous version")
            self.assertFalse((root / "accounts.py").exists())
            ready.side_effect = None
            command.reset_mock()
            installer.upgrade(script.parent, home)
            # A repeated upgrade does not restart an already up-to-date service.
            installer.upgrade(script.parent, home)
            for name in installer.SOURCES:
                self.assertEqual((root / name).read_bytes(), (script.parent / name).read_bytes())
            backups = list(root.glob("before-upgrade-*"))
            self.assertEqual(len(backups), 2)  # Failed attempt and success, never a no-op.
            for saved in backups:
                self.assertEqual({f.name for f in saved.iterdir()}, {"check.py", "server.py"})
                self.assertEqual((saved / "check.py").read_text(), "# Previous version")
            self.assertEqual((root / "service.env").read_bytes(), env)
            self.assertEqual(unit.read_text(), installer.SERVICE)
            self.assertNotIn(OWNER, output.getvalue())
            self.assertEqual([c.args[2] for c in command.call_args_list], ["show", "restart", "show"])
            self.assertTrue(all(c.args[:2] == ("systemctl", "--user") for c in command.call_args_list))

    def test_owner_must_be_an_online_user(self):
        self.assertEqual(installer.identity(STATUS), (OWNER, ADDRESS))
        for overrides in [{"Tags": ["tag:service"]}, {"Online": False}, {"UserID": 8}]:
            with self.assertRaises(SystemExit):
                installer.identity({**STATUS, "Self": {**STATUS["Self"], **overrides}})
        with self.assertRaises(SystemExit):
            installer.identity({**STATUS, "BackendState": "Stopped"})

    def test_serve_rejects_conflicting_listeners_and_funnels(self):
        route = installer.existing_route
        self.assertFalse(route(None, ADDRESS))
        self.assertFalse(route({"TCP": {"443": {"HTTPS": True}}}, ADDRESS))
        self.assertTrue(route(ROUTE, ADDRESS))
        for cfg in [
            {"TCP": {"8443": {"TCPForward": "localhost:9000"}}},
            {"Foreground": {"session": ROUTE}},
            {"Services": {"svc:x": ROUTE}},
            {**ROUTE, "AllowFunnel": {ADDRESS: True}},
            {"Web": {"other.ts.net:443": {"Handlers": {"/": {"Proxy": installer.TARGET}}}}},
            {"Web": {ADDRESS: {"Handlers": {"/": {"Proxy": "http://localhost:5000"}}}}},
            {"Unknown": {}},
        ]:
            with self.assertRaises(SystemExit):
                route(cfg, ADDRESS)

    def test_path_is_quoted_and_cannot_set_extra_variables(self):
        env = installer.environment(OWNER, "codex", '/usr/bin:/home/a b/"quoted"')
        self.assertIn(b'PATH="/usr/bin:/home/a b/\\"quoted\\""', env)
        for path in [".:/usr/bin", "/usr/bin:", "/usr/bin\nATTACK=1"]:
            with self.assertRaises(SystemExit):
                installer.environment(OWNER, "codex", path)

    def test_dry_run_preserves_topology_and_allows_a_rerun(self):
        with tempfile.TemporaryDirectory() as tmp, \
                patch.dict(os.environ, {"PATH": "/test/bin:/usr/bin"}), \
                patch.object(installer, "run", return_value="") as command, \
                patch.object(installer.shutil, "which", return_value=None), \
                patch.object(installer, "status") as status, \
                patch.object(installer.socket, "socket") as sock, \
                patch.object(installer, "wait_ready"), \
                contextlib.redirect_stdout(io.StringIO()) as out, \
                contextlib.redirect_stderr(io.StringIO()) as err:
            home = Path(tmp)
            status.side_effect = [STATUS, None, STATUS, None, ROUTE,
                                  STATUS, ROUTE, STATUS, ROUTE]
            # Keep the path used in the Linux unit POSIX even on a Windows test host.
            env_builder = installer.environment
            def make_env(owner, providers, path):
                self.assertTrue(path.endswith(str(home / ".local/bin")))
                return env_builder(owner, providers, "/test/bin:/usr/bin:/home/example/.local/bin")
            env_patch = patch.object(installer, "environment", side_effect=make_env)
            env_patch.start()
            self.addCleanup(env_patch.stop)
            installer.install(script.parent, home, "codex,claude")
            mode = home / ".local/share/room-left/refresh-mode"
            self.assertEqual(mode.read_bytes(), b"manual\n")
            mode.write_bytes(b"automatic\n")
            installer.install(script.parent, home, "grok")
            self.assertEqual(mode.read_bytes(), b"automatic\n")
            self.assertEqual(out.getvalue(), (ADDRESS + "\n") * 2)
            self.assertNotIn(OWNER, err.getvalue())
            self.assertIn("grok is missing", err.getvalue())
            self.assertEqual([c.args for c in command.call_args_list if c.args[0] == "tailscale"],
                             [("tailscale", "serve", "--bg", "--https=8443", installer.TARGET)])
            unit = (home / ".config/systemd/user" / installer.UNIT).read_text()
            self.assertNotIn(OWNER, unit)
            env = (home / ".local/share/room-left/service.env").read_text()
            self.assertIn("ROOMLEFT_PROVIDERS=grok", env)
            self.assertIn("ROOMLEFT_OWNER=" + OWNER, env)
            sock.return_value.__enter__.return_value.bind.side_effect = OSError()
            status.side_effect = [STATUS, None]
            with self.assertRaisesRegex(SystemExit, "8443"):
                installer.install(script.parent, home, "codex")
            status.side_effect = [STATUS, ROUTE]
            with self.assertRaisesRegex(SystemExit, "38761"):
                installer.install(script.parent, home, "codex")


if __name__ == "__main__":
    unittest.main()
