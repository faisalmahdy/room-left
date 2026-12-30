"""No real network calls, shell commands or disk counters."""
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import MagicMock, patch
import zipfile

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
import bundle
import capacity
import report
from test_capacity import network as sample_network, REPORT


def network():
    data = sample_network()
    data["Peer"]["a"]["OS"] = "linux"
    return data


class ReporterTests(unittest.TestCase):
    def test_target_is_an_online_same_owner_linux_server(self):
        data = network()
        for name in ["device-2", "device-2.test.ts.net", "device-2.test.ts.net:8443"]:
            self.assertEqual(report.identify(data, name), ("device-2.test.ts.net", "node2", "node1"))
        for invalid in ["device-1", "device-3", "device-4", "device-5", "100.96.0.2", "device-2.other.ts.net",
                        "device-2.test.ts.net:9000", "https://device-2.test.ts.net", "device-2/path"]:
            with self.subTest(target=invalid), self.assertRaises(capacity.Unavailable):
                report.identify(data, invalid)
        for invalid in [{"Online": False}, {"OS": "android"}, {"DNSName": "device-2.other.ts.net."}]:
            data = network()
            data["Peer"]["a"].update(invalid)
            with self.assertRaises(capacity.Unavailable):
                report.identify(data, "device-2")

    @patch.object(report.sys, "platform", "linux")
    @patch.object(report.shutil, "which", return_value=str(Path(__file__).resolve()))
    @patch.object(report, "run", return_value=json.dumps(network()))
    @patch.object(capacity, "local", return_value=capacity.validate(REPORT))
    @patch.object(report.http.client, "HTTPSConnection")
    def test_handshake_and_upload_only_counters(self, connect, local, run, which):
        conn = connect.return_value
        get = MagicMock(status=200)
        get.headers.get_content_type.return_value = "application/json"
        get.read.return_value = b'{"version":1,"selfId":"node2","viewerId":"node1"}'
        conn.getresponse.side_effect = [get, MagicMock(status=204)]
        pinned = report.report("device-2")
        self.assertEqual(pinned, ("node2", "node1"))
        connect.assert_called_once_with("device-2.test.ts.net", 8443, timeout=6)
        first, second = conn.request.call_args_list
        self.assertEqual(first.args, ("GET", "/v1/capacity"))
        self.assertEqual(second.args, ("PUT", "/v1/capacity"))
        self.assertEqual(json.loads(second.kwargs["body"]), REPORT)
        connect.reset_mock()
        with self.assertRaises(capacity.Unavailable):
            report.report("device-2", ("different", "node1"))
        connect.assert_not_called()
        conn.getresponse.side_effect = [MagicMock(status=302)]
        with self.assertRaises(capacity.Unavailable):
            report.report("device-2")
        self.assertEqual(conn.request.call_count, 1)

    def test_mac_uses_page_size_and_counts_an_apfs_pool_once(self):
        vm = "Mach Virtual Memory Statistics: (page size of 16384 bytes)\nPages free:  500.\nPages inactive:  200.\n"
        mounts = """/dev/disk3s1s1 on / (apfs, sealed, local, read-only)
/dev/disk3s5 on /System/Volumes/Data (apfs, local)
/dev/disk3s8 on /Volumes/Work (apfs, local)
another:/network on /Volumes/Share (nfs, nodev)
/dev/disk7s1 on /Volumes/Personal Name (exfat, local)
"""
        def disk(path, name, fmt, removable):
            return dict(name=name, format=fmt, total=50, available=0, removable=removable)
        load = "       cpu    load average\n us sy id   1m   5m   15m\n  9  9 82  1.5 1.7 1.8\n 12  8 80  1.5 1.7 1.8\n"
        with patch.object(report, "run", side_effect=["16000000\n", vm, mounts, load]), \
                patch.object(capacity, "volume", side_effect=disk):
            result = report.mac_reading()
        self.assertEqual(result["memory"], {"total": 16000000, "available": 700 * 16384})
        self.assertEqual([d["name"] for d in result["disks"]], ["/", "Volume 2"])
        self.assertNotIn("Personal", str(result))
        self.assertEqual(result["cpu"], 20.0, "the line since boot is ignored")

    def test_portable_bundle_contains_only_the_reporter(self):
        with tempfile.TemporaryDirectory() as folder:
            dest = Path(folder) / "reporter.pyz"
            bundle.reporter(dest)
            with zipfile.ZipFile(dest) as app:
                self.assertEqual(set(app.namelist()), {"capacity.py", "__main__.py"})
                for name in app.namelist():
                    compile(app.read(name), name, "exec")


if __name__ == "__main__":
    unittest.main()
