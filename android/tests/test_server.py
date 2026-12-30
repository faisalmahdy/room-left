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
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
import server


class FeedTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.state = Path(tmp.name)
        self.data = server.Readings(["codex", "claude"], self.state, automatic=False)
        self.owner = "test@example.org"
        self.fleet = Mock()
        handler = partial(server.Usage, owner=self.owner, readings=self.data, fleet=self.fleet)
        service = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.addCleanup(service.server_close)
        threading.Thread(target=service.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(service.shutdown)
        self.address = service.server_address

    def request(self, *owners, path="/v1/usage", method="GET", headers=()):
        client = HTTPConnection(*self.address, timeout=5)
        try:
            client.putrequest(method, path)
            for value in owners:
                client.putheader("Tailscale-User-Login", value)
            for name, value in headers:
                client.putheader(name, value)
            client.endheaders()
            response = client.getresponse()
            return response.status, response.getheader("Cache-Control"), response.read()
        finally:
            client.close()

    def refresh(self, *extra, **changes):
        headers = {"Tailscale-User-Login": self.owner, "X-Forwarded-For": "100.96.0.2",
                   "X-Forwarded-Proto": "https", "Content-Length": "0",
                   "Content-Type": "application/octet-stream", "X-Room-Left-Refresh": "1", **changes}
        return self.request(path="/v1/usage/refresh", method="POST",
                            headers=[(k, v) for k, v in headers.items() if v is not None] + list(extra))

    def test_only_the_server_owner_can_read(self):
        for owners in [(), ("other@example.org",), (self.owner, self.owner)]:
            self.assertEqual(self.request(*owners)[0], 403)
        self.assertEqual(self.request(self.owner, path="/v1/usage?run=codex")[0], 404)
        self.assertEqual(self.request(self.owner, method="POST")[0], 404)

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
        self.assertEqual(packet["serverVersion"], "0.3.4")
        entry = packet["providers"]["codex"]
        self.assertEqual(entry["report"], report)
        self.assertGreater(entry["checkedAt"], 0)
        self.assertEqual(packet["providers"]["claude"], {"error": "pending"})

    def test_refresh_requires_an_explicit_native_request_from_a_known_owner_device(self):
        with patch.object(server.check, "collect") as check:
            self.assertEqual(self.request(self.owner, path="/v1/usage/refresh")[0], 404)
            for headers in ({"Tailscale-User-Login": None}, {"Tailscale-User-Login": "another"},
                            {"Tailscale-Funnel-Request": "1"}, {"X-Forwarded-Proto": "http"},
                            {"X-Forwarded-For": "100.96.0.2,100.96.0.3"}, {"X-Forwarded-For": None},
                            {"X-Room-Left-Refresh": None}, {"X-Room-Left-Refresh": "0"},
                            {"Origin": "https://example.org"}, {"Sec-Fetch-Site": "same-origin"},
                            {"Cookie": "session=private"}):
                with self.subTest(headers=headers):
                    self.assertEqual(self.refresh(**headers)[0], 403)
            for key in ("X-Room-Left-Refresh", "Tailscale-User-Login", "X-Forwarded-For"):
                self.assertEqual(self.refresh((key, "1"))[0], 403)
            for headers in ({"Content-Length": None}, {"Content-Length": "1"},
                            {"Transfer-Encoding": "chunked"}, {"Content-Encoding": "gzip"}):
                self.assertEqual(self.refresh(**headers)[0], 400)
            self.assertEqual(self.refresh(("Content-Length", "0"))[0], 400)
            self.fleet.authorize.assert_not_called()
            self.fleet.authorize.side_effect = PermissionError()
            self.assertEqual(self.refresh()[0], 403)
            self.fleet.authorize.assert_called_once_with("100.96.0.2")
            self.fleet.authorize.side_effect = server.capacity.Unavailable()
            self.assertEqual(self.refresh()[0], 503)
            check.assert_not_called()

    def test_dates_are_read_only_on_both_usage_responses(self):
        expected = {"codex": {"kind": "monthly", "date": "2028-01-31"}}
        with patch.object(server.check, "collect", return_value={"error": "signed_out"}) as check:
            (self.state / "codex.subscription").write_text("monthly 2028-01-31\n")
            self.assertEqual(json.loads(self.request(self.owner)[2])["subscriptions"], expected)
            self.assertEqual(self.request(self.owner, method="PUT")[0], 404)
            self.assertEqual(self.request(self.owner, method="POST", path="/v1/subscriptions")[0], 404)
            check.assert_not_called()
            self.assertEqual(json.loads(self.refresh()[2])["subscriptions"], expected)
            self.assertEqual(check.call_count, 2)

    def test_manual_checks_coalesce_and_never_run_on_start_or_get(self):
        gate = threading.Event()
        ready = threading.Barrier(3, timeout=3)

        def collect(name):
            ready.wait()
            gate.wait(timeout=3)
            return {"sample": name}

        with patch.object(server.check, "collect", side_effect=collect) as check:
            self.data.start(threading.Event())
            packet = json.loads(self.request(self.owner)[2])
            self.assertFalse(packet["automatic"])
            self.assertFalse(packet["refreshInProgress"])
            check.assert_not_called()
            try:
                with patch.object(server, "REFRESH_WAIT", 0.03):
                    code, cache, body = self.refresh()
                    self.assertEqual((code, cache), (202, "private, no-store"))
                    self.assertTrue(json.loads(body)["refreshInProgress"])
                    ready.wait()  # Both checks are in flight.
                    self.assertEqual(self.refresh()[0], 202)
                    self.assertTrue(json.loads(self.request(self.owner)[2])["refreshInProgress"])
            finally:
                gate.set()
            code, _, body = self.refresh()
            self.assertEqual(code, 200)
            self.assertFalse(json.loads(body)["refreshInProgress"])
            self.assertEqual(self.request(self.owner)[2], body)
            self.assertEqual(self.refresh()[2], body)
            self.assertEqual(check.call_count, 2)
            check.side_effect = lambda name: {"error": "signed_out"}
            self.data.next_refresh = 0
            self.assertEqual(self.refresh()[0], 200)
            self.assertEqual(check.call_count, 4)

    def test_manual_checks_honor_pause_markers_and_fail_closed_on_write_failure(self):
        (self.state / "codex.paused").touch()
        with patch.object(server.check, "collect", return_value={"error": "spent"}) as check, \
                patch.object(Path, "touch", side_effect=OSError()):
            for _ in range(2):
                self.data.next_refresh = 0
                packet = json.loads(self.refresh()[2])
                self.assertEqual(packet["providers"]["codex"]["error"], "spent")
                self.assertEqual(packet["providers"]["claude"]["error"], "failed")
            check.assert_called_once_with("claude")

    def test_automatic_checks_preserve_schedules_and_do_not_duplicate_on_post(self):
        stop = threading.Event()
        self.data.automatic = True
        with patch.object(server.check, "collect", return_value={"error": "missing"}) as check:
            try:
                self.data.start(stop)
                for _ in range(2):
                    packet = json.loads(self.refresh()[2])
                    self.assertTrue(packet["automatic"])
                    self.assertFalse(packet["refreshInProgress"])
                    self.assertEqual(packet["providers"]["codex"]["error"], "missing")
                self.assertEqual(check.call_count, 2)
            finally:
                stop.set()

    def test_mode_without_file_preserves_prior_automatic_schedule(self):
        self.assertTrue(server.automatic_mode(self.state))
        path = self.state / "refresh-mode"
        path.write_bytes(b"manual\n")
        self.assertFalse(server.automatic_mode(self.state))
        path.write_bytes(b"automatic\n")
        self.assertTrue(server.automatic_mode(self.state))
        path.write_bytes(b"unknown")
        with self.assertRaises(SystemExit):
            server.automatic_mode(self.state)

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
