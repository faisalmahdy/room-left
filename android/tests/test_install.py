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
            installer.install(script.parent, home, "grok")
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
