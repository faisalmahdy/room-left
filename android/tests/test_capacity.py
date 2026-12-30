"""Capacity protocol tests use loopback, fake counters and a synthetic tailnet."""
from base64 import b64encode
from functools import partial
import hashlib
from http.client import HTTPConnection
from http.server import ThreadingHTTPServer
import json
from pathlib import Path
import sys
import threading
from types import SimpleNamespace
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
import capacity
import server


OWNER = "tester@example.org"
REPORT = {"version": 1, "memory": {"total": 1024, "available": 250},
          "disks": [{"name": "C:", "format": "NTFS", "total": 4000, "available": 0,
                     "free": 10, "removable": False}]}


def node(n, **kwargs):
    return {"ID": f"node{n}", "UserID": 1, "TailscaleIPs": [f"100.96.0.{n}", f"fd7a:115c:a1e0::{n}"],
            "Online": True, "OS": "linux", "DNSName": f"device-{n}.test.ts.net.",
            "PublicKey": "private", **kwargs}


def network():
    return {"Self": node(1), "BackendState": "Running", "User": {"1": {"LoginName": OWNER}},
            "Peer": {"a": node(2, OS="windows"), "b": node(3, OS="android", Online=False,
                     LastSeen="2026-11-02T03:20:00Z"), "c": node(4, UserID=2), "d": node(5, Tags=["tag:db"])}}


class CapacityTests(unittest.TestCase):
    def test_ram_uses_available_and_keeps_swap_separate(self):
        memory, swap = capacity._ram("MemTotal: 20 kB\nMemFree: 1 kB\nMemAvailable: 8 kB\n"
                                     "SwapTotal: 5 kB\nSwapFree: 0 kB\n")
        self.assertEqual(memory, {"total": 20480, "available": 8192})
        self.assertEqual(swap, {"total": 5120, "available": 0})
        self.assertEqual(capacity._ram("MemTotal: 20 kB\nSwapTotal: 0 kB\n"), (None, None))

    def test_local_volumes_not_subvolumes_or_network_shares(self):
        mounts = r"""10 1 0:41 /@home /home rw - btrfs /dev/nvme0n1p2 rw
11 1 0:42 /@ / rw - btrfs /dev/nvme0n1p2 rw
12 1 8:1 / /boot rw - vfat /dev/sda1 rw
13 1 0:55 / /share rw - nfs4 example:/data rw
14 1 8:2 / /run/media/user/My\040files rw - ntfs3 /dev/sda2 rw
15 1 8:3 / /data rw - ext4 /dev/sdb1 rw
16 1 0:88 / /dev/shm rw - tmpfs tmpfs rw"""
        stat = SimpleNamespace(f_frsize=4096, f_blocks=100, f_bfree=20, f_bavail=15)
        with patch.object(capacity.os, "statvfs", create=True, side_effect=[stat, OSError(), stat]) as fs, \
                patch.object(capacity, "_removable", side_effect=[False, False, True]):
            disks = capacity._volumes(mounts)
        self.assertEqual([call.args[0] for call in fs.call_args_list], ["/", "/data", "/run/media/user/My files"])
        self.assertEqual([d["name"] for d in disks], ["/", "Removable 2"])
        self.assertEqual(disks[0], dict(name="/", format="btrfs", total=409600,
                                       available=61440, free=81920, removable=False))
        self.assertNotIn("user", str(disks))

    def test_schema_rejects_claimed_identity_and_private_data(self):
        disk = REPORT["disks"][0]
        capacity.validate(REPORT)
        for bad in (
            {"id": "node1"}, {"at": 123}, {"version": True}, {"version": 2}, {"memory": {}},
            {"memory": {"total": 0, "available": 0}}, {"memory": {"total": 15, "available": 16}},
            {"memory": {"total": 2**53, "available": 5}}, {"memory": {"total": 10, "available": True}},
            {"cpu": -1}, {"cpu": 101}, {"cpu": True}, {"cpu": "5"}, {"cpu": float("nan")},
            {"memory": None, "disks": []}, {"memory": {"total": 10, "available": 8.5}},
            {"disks": [disk] * 33}, {"disks": [disk, disk]}, {"disks": [{"total": 50}]},
            *({"disks": [{**disk, **change}]} for change in (
                {"name": "/home/private"}, {"format": "<html>"}, {"free": -1}, {"available": 11},
                {"path": "/secret"}, {"removable": 1})),
        ):
            with self.subTest(bad=bad), self.assertRaises(ValueError):
                capacity.validate({**REPORT, **bad})

    def test_cpu_is_optional_and_covers_the_time_between_readings(self):
        self.assertNotIn("cpu", capacity.validate(REPORT))
        self.assertEqual(capacity.validate({**REPORT, "cpu": 12.34})["cpu"], 12.3)
        # Waiting on a disk is idle time. Guest time is already in user time.
        first = "cpu  100 0 50 800 40 0 10 0 25 0\ncpu0 1"
        second = "cpu  150 0 50 940 50 0 10 0 60 0\ncpu0 1"
        self.assertEqual(capacity._ticks(first), (1000, 840))
        third = "cpu  250 0 50 1040 50 0 10 0 60 0"
        with patch.object(capacity, "_last", None), patch.object(capacity.time, "sleep") as pause, \
                patch.object(capacity.time, "monotonic", side_effect=[1, 1.25, 16, 500, 500.25]), \
                patch.object(capacity.Path, "read_text", side_effect=[first, second, third, first, second]):
            self.assertEqual(capacity._cpu(), 25.0)
            self.assertEqual(pause.call_count, 1, "a first reading takes two")
            self.assertEqual(capacity._cpu(), 50.0)
            self.assertEqual(pause.call_count, 1, "the next one covers the time since")
            self.assertEqual(capacity._cpu(), 25.0)
            self.assertEqual(pause.call_count, 2, "an old one is not averaged in")
        with patch.object(capacity.Path, "read_text", side_effect=OSError()):
            self.assertIsNone(capacity._cpu())

    def test_only_untagged_devices_owned_by_the_same_login(self):
        host, devices, _ = capacity.inventory(network(), OWNER)
        self.assertEqual(host, "node1")
        self.assertEqual(list(devices), ["node1", "node2", "node3"])
        self.assertIsInstance(devices["node3"]["lastSeen"], int)
        with self.assertRaises(capacity.Unavailable):
            capacity.inventory(network(), "someone-else")
        for override in ({"BackendState": "Stopped"}, {"Self": node(1, Tags=["tag:server"])},
                         {"Self": node(1, Online=False)}, {"Peer": {"a": node(1)}}):
            with self.assertRaises(capacity.Unavailable):
                capacity.inventory({**network(), **override}, OWNER)

    def test_expiry_and_changes_in_tailnet_membership(self):
        group = network()
        fleet = capacity.Fleet(OWNER)
        with patch.object(capacity, "_tailscale", side_effect=lambda owner: capacity.inventory(group, owner)), \
                patch.object(capacity, "local", return_value=capacity.validate(REPORT)), \
                patch.object(capacity.time, "monotonic", return_value=1) as clock:
            fleet.record("100.96.0.2", REPORT)
            clock.return_value = 61
            self.assertIsNotNone(json.loads(fleet.payload("100.96.0.2"))["devices"][1]["sample"])
            clock.return_value = 1 + capacity.RETENTION
            self.assertIsNone(json.loads(fleet.payload("100.96.0.2"))["devices"][1]["sample"])
            fleet.record("100.96.0.2", REPORT)
            del group["Peer"]["a"]
            clock.return_value += 10
            with self.assertRaises(PermissionError):
                fleet.payload("100.96.0.2")
            self.assertEqual(fleet.samples, {})

    def test_idle_cleanup_and_suspend_expire_old_reports(self):
        fleet = capacity.Fleet(OWNER)
        with patch.object(capacity, "_tailscale", return_value=capacity.inventory(network(), OWNER)), \
                patch.object(capacity.time, "monotonic", return_value=10), \
                patch.object(capacity.time, "time", return_value=10) as wall, \
                patch.object(capacity, "local", return_value=capacity.validate(REPORT)):
            fleet.record("100.96.0.2", REPORT)
            wall.return_value += capacity.RETENTION + 1
            self.assertIsNone(json.loads(fleet.payload("100.96.0.2"))["devices"][1]["sample"])
            fleet.record("100.96.0.2", REPORT)
            wall.return_value += capacity.RETENTION
            fleet.cleanup(Mock(wait=Mock(side_effect=[False, True])))
            self.assertFalse(fleet.samples)

    def test_blocked_host_disk_does_not_block_peers_or_spawn_more_workers(self):
        fleet = capacity.Fleet(OWNER)
        started, release = threading.Event(), threading.Event()
        def slow_disk():
            started.set()
            release.wait(4)
            return capacity.validate(REPORT)
        with patch.object(capacity, "_tailscale", return_value=capacity.inventory(network(), OWNER)), \
                patch.object(capacity, "local", side_effect=slow_disk) as read_disk:
            first = threading.Thread(target=fleet.payload, args=("100.96.0.2",), daemon=True)
            first.start()
            try:
                self.assertTrue(started.wait(2))
                fleet.record("100.96.0.2", REPORT)
                packet = json.loads(fleet.payload("100.96.0.2"))
                self.assertIsNone(packet["devices"][0]["sample"])
                self.assertEqual(packet["devices"][1]["sample"]["memory"], REPORT["memory"])
                read_disk.assert_called_once()
            finally:
                release.set()
                first.join(2)

    def test_largest_valid_inventory_fits_the_client_limit(self):
        fleet = capacity.Fleet(OWNER)
        group = network()
        group["Peer"] = {str(i): node(i, ID=f"{i:064}", OS="x" * 20, DNSName="x" * 63 + ".test.ts.net.")
                         for i in range(2, capacity.MAX_DEVICES + 1)}
        space = dict(total=capacity.MAX_BYTES, available=capacity.MAX_BYTES)
        disks = [dict(**space, name=f"Removable {i}", format="x" * 16, removable=False,
                      free=capacity.MAX_BYTES) for i in range(1, capacity.MAX_DISKS + 1)]
        report = dict(version=1, memory=space, swap=space, disks=disks)
        with patch.object(capacity, "_tailscale", return_value=capacity.inventory(group, OWNER)), \
                patch.object(capacity, "local", return_value=capacity.validate(report)):
            for i in range(2, capacity.MAX_DEVICES + 1):
                fleet.record(f"100.96.0.{i}", report)
            body = fleet.payload("100.96.0.2")
            self.assertLessEqual(len(body), capacity.MAX_FEED)
            self.assertEqual(len(json.loads(body)["devices"]), capacity.MAX_DEVICES)


class DeviceFeed(unittest.TestCase):
    def setUp(self):
        fleet = capacity.Fleet(OWNER)
        handler = partial(server.Usage, owner=OWNER, readings=None, fleet=fleet)
        service = ThreadingHTTPServer(("127.0.0.1", 0), handler)
        self.addCleanup(service.server_close)
        threading.Thread(target=service.serve_forever, args=(0.02,), daemon=True).start()
        self.addCleanup(service.shutdown)
        self.address = service.server_address
        for mock in (patch.object(capacity, "_tailscale", return_value=capacity.inventory(network(), OWNER)),
                     patch.object(capacity, "local", return_value=capacity.validate(REPORT))):
            mock.start()
            self.addCleanup(mock.stop)

    def request(self, method="GET", body=None, path="/v1/capacity", **changes):
        headers = {"Tailscale-User-Login": OWNER, "X-Forwarded-For": "100.96.0.2",
                   "X-Forwarded-Proto": "https", "Content-Type": "application/json", **changes}
        client = HTTPConnection(*self.address, timeout=3)
        try:
            client.request(method, path, json.dumps(body) if body is not None else None, headers)
            res = client.getresponse()
            self.headers = res.headers
            return res.status, res.getheader("Cache-Control"), res.read()
        finally:
            client.close()

    def test_put_belongs_to_the_source_device_and_never_triggers_quotas(self):
        with patch.object(server.check, "collect") as collect:
            self.assertEqual(self.request("PUT", REPORT, **{"X-Forwarded-For": "fd7a:115c:a1e0::2"})[0], 204)
            code, cache, body = self.request()
            collect.assert_not_called()
        self.assertEqual((code, cache), (200, "private, no-store"))
        packet = json.loads(body)
        self.assertEqual((packet["selfId"], packet["viewerId"]), ("node1", "node2"))
        self.assertEqual(len(packet["devices"]), 3)
        sample = packet["devices"][1]["sample"]
        self.assertLessEqual(sample.pop("at"), packet["generatedAt"])
        self.assertEqual(sample, capacity.validate(REPORT))
        self.assertIsNone(packet["devices"][2]["sample"])
        for secret in (b"private", b"100.96", b"ts.net", b"tester", b"node4", b"node5"):
            self.assertNotIn(secret, body)

    def test_unauthorized_callers_and_malformed_uploads(self):
        for headers in ({"Tailscale-User-Login": "another"}, {"X-Forwarded-Proto": "http"},
                        {"Tailscale-Funnel-Request": "1"}, {"X-Forwarded-For": "100.96.0.1"},
                        {"X-Forwarded-For": "100.96.0.4"}, {"X-Forwarded-For": "100.96.0.5"},
                        {"X-Forwarded-For": "100.96.0.3, 100.96.0.2"}):
            with self.subTest(headers=headers):
                self.assertEqual(self.request(**headers)[0], 403)
                self.assertEqual(self.request("PUT", REPORT, **headers)[0], 403)
        self.assertEqual(self.request("PUT", REPORT, path="/v1/usage")[0], 404)
        self.assertEqual(self.request(path="/v1/capacity?q=abc")[0], 404)
        self.assertEqual(self.request("PUT", REPORT, **{"Content-Type": "text/plain"})[0], 415)
        self.assertEqual(self.request("PUT", {**REPORT, "id": "node3"})[0], 400)
        self.assertEqual(self.request("PUT", "x" * 16384)[0], 413)
        self.assertIsNone(json.loads(self.request()[2])["devices"][1]["sample"])

    def test_dashboard_is_read_only_and_requires_the_same_private_identity(self):
        for path in ("/", "/devices"):
            for denied in ({"Tailscale-User-Login": "another"}, {"X-Forwarded-Proto": "http"},
                           {"Tailscale-Funnel-Request": "1"}, {"X-Forwarded-For": "100.96.0.5"}):
                self.assertEqual(self.request(path=path, **denied)[0], 403)
            self.assertEqual(self.request("PUT", REPORT, path=path)[0], 404)
            with patch.object(capacity, "local") as local:
                code, cache, body = self.request(path=path)
                local.assert_not_called()
            self.assertEqual((code, cache), (200, "private, no-store"))
            self.assertEqual(self.headers.get_content_type(), "text/html")
            self.assertEqual(self.headers["Referrer-Policy"], "no-referrer")
            self.assertEqual(self.headers["X-Frame-Options"], "DENY")
            policy = self.headers["Content-Security-Policy"]
            self.assertIn("connect-src 'self'", policy)
            self.assertIn("frame-ancestors 'none'", policy)
            self.assertNotIn("unsafe-inline", policy)
            for tag in ("script", "style"):
                source = body.split(f"<{tag}>".encode())[1].split(f"</{tag}>".encode())[0]
                digest = b64encode(hashlib.sha256(source).digest()).decode()
                self.assertIn(f"{tag}-src 'sha256-{digest}'", policy)
            self.assertNotIn(b"100.96.", body)
            self.assertNotIn(OWNER.encode(), body)
        for path in ("/devices?data=1", "/devices.html", "/service.env", "/server.py"):
            self.assertEqual(self.request(path=path)[0], 404)


if __name__ == "__main__":
    unittest.main()
