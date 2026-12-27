"""Use synthetic reports, fake timestamps and loopback clients only."""
from functools import partial
from http.client import HTTPConnection
from http.server import ThreadingHTTPServer
import json
from pathlib import Path
import sys
import tempfile
import threading
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
import server


class FeedTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.state = Path(tmp.name)
        self.data = server.Readings(["codex", "claude"], self.state)
        self.owner = "test@example.org"
        handler = partial(server.Usage, owner=self.owner, readings=self.data)
        service = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.addCleanup(service.server_close)
        threading.Thread(target=service.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(service.shutdown)
        self.address = service.server_address

    def request(self, *owners, path="/v1/usage", method="GET"):
        client = HTTPConnection(*self.address, timeout=3)
        try:
            client.putrequest(method, path)
            for value in owners:
                client.putheader("Tailscale-User-Login", value)
            client.endheaders()
            response = client.getresponse()
            return response.status, response.getheader("Cache-Control"), response.read()
        finally:
            client.close()

    def test_only_the_server_owner_can_read(self):
        for owners in [(), ("other@example.org",), (self.owner, self.owner)]:
            self.assertEqual(self.request(*owners)[0], 403)
        self.assertEqual(self.request(self.owner, path="/v1/usage?run=codex")[0], 404)
        self.assertEqual(self.request(self.owner, method="POST")[0], 501)

    def test_reads_never_launch_a_check(self):
        report = {"id": 2, "result": {"rateLimits": {"primary": {"usedPercent": 42}}}}
        with patch.object(server.check, "collect", return_value=report) as check:
            self.data.update("codex")
            status, cache, body = self.request(self.owner)
            self.assertEqual((status, cache), (200, "private, no-store"))
            self.assertEqual(body, self.request(self.owner)[2])
            check.assert_called_once_with("codex")
        packet = json.loads(body)
        self.assertEqual(packet["version"], 1)
        self.assertEqual(packet["serverVersion"], "0.3.1")
        entry = packet["providers"]["codex"]
        self.assertEqual(entry["report"], report)
        self.assertGreater(entry["checkedAt"], 0)
        self.assertEqual(packet["providers"]["claude"], {"error": "pending"})

    def test_higgsfield_is_opt_in_and_never_keeps_a_previous_workspace(self):
        self.assertNotIn("higgsfield", json.loads(self.data.payload())["providers"])
        self.assertEqual(json.loads(server.Readings([], self.state).payload())["providers"], {})
        data = server.Readings(["codex", "higgsfield"], self.state)
        report = {"credits": 0, "plan": "Ultra"}
        issue = {"error": "choose_workspace"}
        with patch.object(server.check, "collect", side_effect=[report, issue]) as check:
            data.update("higgsfield")
            providers = json.loads(data.payload())["providers"]
            self.assertEqual(providers["codex"], {"error": "pending"})
            entry = providers["higgsfield"]
            self.assertEqual(set(entry), {"report", "checkedAt", "offsetSecs"})
            self.assertEqual(entry["report"], report)
            data.update("higgsfield")
            self.assertEqual(json.loads(data.payload())["providers"]["higgsfield"], issue)
            self.assertEqual([call.args for call in check.call_args_list], [("higgsfield",)] * 2)

    def test_pause_outlives_a_restart(self):
        with patch.object(server.check, "collect", return_value={"error": "spent"}) as check:
            self.data.watch("claude", threading.Event())
            again = server.Readings(["claude"], self.state)
            again.watch("claude", threading.Event())
            check.assert_called_once_with("claude")
            self.assertEqual(again.rows["claude"], {"error": "spent"})


if __name__ == "__main__":
    unittest.main()
