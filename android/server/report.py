"""Report only CPU, RAM and local disk counters from a Linux computer or Mac to your Room Left server."""
import argparse
import contextlib
import http.client
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

if not globals().get("__loader__") or not hasattr(__loader__, "archive"):
    sys.path.insert(0, str(Path(__file__).resolve().parent))
import capacity


def run(*args):
    return subprocess.run(args, stdin=subprocess.DEVNULL, capture_output=True, check=True,
                          timeout=5, text=True, env={**os.environ, "LC_ALL": "C"}).stdout


def mac_cpu():
    """The second line covers the second between them. The first is since boot."""
    try:
        lines = run("/usr/sbin/iostat", "-n", "0", "-c", "2", "-w", "1").strip().splitlines()
        return max(0, min(100, 100 - int(lines[-1].split()[2])))
    except (OSError, ValueError, IndexError, subprocess.SubprocessError):
        return None


def mac_reading():
    total = int(run("/usr/sbin/sysctl", "-n", "hw.memsize"))
    stats = run("/usr/bin/vm_stat")
    page = re.search(r"page size of (\d+) bytes", stats)
    pages = dict(re.findall(r"^Pages (free|inactive):\s+(\d+)", stats, re.M))
    if not page or not pages.keys() >= {"free", "inactive"}:
        raise capacity.Unavailable()
    available = (int(pages["free"]) + int(pages["inactive"])) * int(page[1])
    disks, seen = [], set()
    # APFS system and data volumes share a pool. Ignore hidden helper volumes,
    # never send disk names, and never query mounted network shares.
    mounts = re.findall(r"^/dev/(disk\d+)(s[\ds]+) on (/|/Volumes/[^/\n]+) \(([\w+.-]+)[,)]",
                        run("/sbin/mount"), re.M)
    for device, part, path, fmt in sorted(mounts, key=lambda m: m[2] != "/"):
        key = device if fmt == "apfs" else device + part
        if key in seen:
            continue
        name = "/" if path == "/" else f"Volume {len(disks) + 1}"
        disk = capacity.volume(path, name, fmt.upper(), False)
        if disk:
            seen.add(key)
            disks.append(disk)
        if len(disks) == capacity.MAX_DISKS:
            break
    return capacity.validate({"version": 1, "memory": {"total": total, "available": available}, "disks": disks,
                              "cpu": mac_cpu()})


def identify(status, target):
    """The user supplies only a machine name. Use its same-owner MagicDNS origin."""
    me = status["Self"]
    owner = status["User"][str(me["UserID"])]["LoginName"]
    local_id, devices, _ = capacity.inventory(status, owner)
    for node in (status.get("Peer") or {}).values():
        name = node.get("DNSName", "").rstrip(".").lower()
        if (node.get("ID") in devices and node.get("Online") is True and node.get("OS") == "linux"
                and re.fullmatch(r"[a-z0-9-]{1,63}\.[a-z0-9-]{1,63}\.ts\.net", name)
                and name.partition(".")[2] == me["DNSName"].lower().rstrip(".").partition(".")[2]
                and target in (name.split(".")[0], name, name + ":8443")):
            return name, node["ID"], local_id
    raise capacity.Unavailable()


def report(target, pinned=None):
    cli = shutil.which("tailscale")
    if not cli and sys.platform == "darwin":
        cli = "/Applications/Tailscale.app/Contents/MacOS/Tailscale"
    if not cli or not os.path.isabs(cli):
        raise capacity.Unavailable()
    host, server_id, viewer_id = identify(json.loads(run(cli, "status", "--json")), target)
    if pinned and pinned != (server_id, viewer_id):
        raise capacity.Unavailable()
    # http.client verifies TLS, does not follow redirects or send ambient
    # credentials, and does not consult proxy environment variables.
    endpoint = "/v1/capacity"
    with contextlib.closing(http.client.HTTPSConnection(host, 8443, timeout=6)) as conn:
        if not pinned:
            conn.request("GET", endpoint, headers={"Accept": "application/json"})
            response = conn.getresponse()
            if response.status != 200 or response.headers.get_content_type() != "application/json":
                raise capacity.Unavailable()
            body = response.read(capacity.MAX_FEED + 1)
            if len(body) > capacity.MAX_FEED:
                raise capacity.Unavailable()
            feed = json.loads(body)
            if (feed["version"], feed["selfId"], feed["viewerId"]) != (1, server_id, viewer_id):
                raise capacity.Unavailable()
        sample = mac_reading() if sys.platform == "darwin" else capacity.local()
        payload = json.dumps({"version": 1, **sample}, separators=(",", ":")).encode()
        if len(payload) > capacity.MAX_REPORT:
            raise capacity.Unavailable()
        conn.request("PUT", endpoint, body=payload, headers={"Content-Type": "application/json"})
        if conn.getresponse().status != 204:
            raise capacity.Unavailable()
    return server_id, viewer_id


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("server", help="Tailscale machine name of your Linux server")
    parser.add_argument("--once", action="store_true", help="Send a single reading and exit")
    args = parser.parse_args()
    if sys.platform not in {"linux", "darwin"} or sys.version_info < (3, 10):
        parser.error("Use Python 3.10+ on Linux or macOS.")
    pinned, online = None, None
    while True:
        try:
            pinned = report(args.server.lower(), pinned)
            if not online:
                print("Capacity sent." if args.once else
                      "Sharing CPU, RAM and storage every 15 seconds. Press Ctrl+C to stop.", flush=True)
            if args.once:
                return
            online = True
        except (OSError, ValueError, AttributeError, KeyError, TypeError, RecursionError,
                capacity.Unavailable, subprocess.SubprocessError, http.client.HTTPException):
            if not pinned:
                sys.exit("Could not send. Check Tailscale, the server name and the Room Left service.")
            if online:
                print("Sharing paused. Retrying in 30 seconds.", file=sys.stderr, flush=True)
            online = False
        time.sleep(15 if online else 30)


if __name__ == "__main__":
    with contextlib.suppress(KeyboardInterrupt):
        main()
