"""Private, in-memory device readings. Nothing here invokes an AI provider."""
from concurrent.futures import Future, TimeoutError
from datetime import datetime
import ipaddress
import json
import os
from pathlib import Path
import re
import subprocess
import threading
import time


MAX_REPORT = 16 * 1024
# Fits 128 devices with 32 fully populated, validated disks apiece.
MAX_FEED = 1024 * 1024
MAX_BYTES = (1 << 53) - 1  # Integer bytes round-trip through the desktop webview.
MAX_DISKS = 32
MAX_DEVICES = 128
RETENTION = 24 * 60 * 60
_FORMATS = {"btrfs", "ext2", "ext3", "ext4", "exfat", "f2fs", "fuseblk",
            "hfsplus", "jfs", "ntfs", "ntfs3", "vfat", "xfs", "zfs"}
_NAMES = re.compile(r"[A-Z]:|/|/home|/data|/srv|/var|Internal|Storage|Disk|"
                    r"(?:Disk|Volume|Storage|Removable) [1-9][0-9]?")
_FORMAT = re.compile(r"[a-zA-Z0-9_.+-]{1,16}")
_ID = re.compile(r"[a-zA-Z0-9_-]{1,64}")
_LABEL = re.compile(r"[a-z0-9-]{1,63}")


class Unavailable(Exception):
    """Fail closed without sending daemon errors, addresses or logins to a client."""


def _pair(value, *, disk=False):
    if not isinstance(value, dict):
        raise ValueError()
    allowed = {"total", "available"}
    if disk:
        allowed.update(("name", "format", "removable", "free"))
    if value.keys() - allowed:
        raise ValueError()
    total, available = value.get("total"), value.get("available")
    free = value.get("free", available)
    if (any(type(v) is not int for v in (total, available, free))
            or not 0 <= available <= free <= total <= MAX_BYTES or not total):
        raise ValueError()
    return value


def validate(data):
    """Accept only counters and generic volume identifiers. Identity comes from Serve."""
    if (not isinstance(data, dict) or data.keys() - {"version", "memory", "swap", "disks", "cpu"}
            or type(data.get("version")) is not int or data["version"] != 1):
        raise ValueError()
    disks = data.get("disks")
    if not isinstance(disks, list) or len(disks) > MAX_DISKS:
        raise ValueError()
    memory = data.get("memory")
    if memory is not None:
        _pair(memory)
    if not disks and memory is None:
        raise ValueError()
    names = set()
    for disk in disks:
        _pair(disk, disk=True)
        name, fmt = disk.get("name"), disk.get("format")
        if (not isinstance(name, str) or not _NAMES.fullmatch(name) or name in names
                or not isinstance(fmt, str) or not _FORMAT.fullmatch(fmt)
                or type(disk.get("removable")) is not bool):
            raise ValueError()
        names.add(name)
    sample = {"memory": memory, "disks": disks}
    if data.get("swap") is not None:
        sample["swap"] = _pair(data["swap"])
    cpu = data.get("cpu")
    if cpu is not None:
        if type(cpu) not in (int, float) or not 0 <= cpu <= 100:
            raise ValueError()
        sample["cpu"] = round(float(cpu), 1)
    return sample


def _ticks(text):
    """(all, idle) from /proc/stat. Guest time is already in user time, and
    waiting on a disk leaves the core free."""
    fields = [int(v) for v in re.match(r"cpu +([0-9 ]+)", text)[1].split()[:8]]
    return sum(fields), fields[3] + fields[4]


_last = None


def _cpu(pause=0.25):
    """Percent busy across all cores since the last reading. A first or old one
    takes a quarter of a second. One worker at a time calls this."""
    global _last
    def now():
        return time.monotonic(), *_ticks(Path("/proc/stat").read_text())
    try:
        before, after = _last, now()
        if before is None or not 0 < after[0] - before[0] < 90 or after[1] <= before[1]:
            before = after
            time.sleep(pause)
            after = now()
        _last = after
        total, idle = after[1] - before[1], after[2] - before[2]
        return round(100 * (total - idle) / total, 1) if 0 <= idle <= total and total else None
    except (OSError, TypeError, ValueError, IndexError):
        return None


def _ram(text):
    # MemAvailable includes reclaimable caches. MemFree alone overstates pressure.
    counters = {k: int(v) * 1024 for k, v in re.findall(
        r"^(MemTotal|MemAvailable|SwapTotal|SwapFree):\s+(\d+) kB", text, re.M)}
    def pair(total, available):
        if total in counters and 0 <= counters.get(available, -1) <= counters[total] and counters[total]:
            return {"total": counters[total], "available": counters[available]}
    return pair("MemTotal", "MemAvailable"), pair("SwapTotal", "SwapFree")


def _removable(dev):
    try:
        block = (Path("/sys/dev/block") / dev).resolve(strict=True)
        if (block / "partition").exists():
            block = block.parent
        return (block / "removable").read_text().strip() == "1" or "/usb" in str(block)
    except OSError:
        return False


def _volumes(text):
    # A Btrfs device often appears once for each subvolume. Bind mounts and
    # subvolumes do not add space. Keep the most recognizable mount point.
    mounts = []
    for line in text.splitlines():
        before, _, after = line.partition(" - ")
        fields, info = before.split(), after.split()
        if len(fields) < 5 or len(info) < 2:
            continue
        dev, target = fields[2], fields[4]
        fmt, source = info[:2]
        if fmt not in _FORMATS or not (source.startswith("/dev/") or fmt == "zfs"):
            continue
        if re.match(r"^/(boot|efi|dev|proc|sys)(/|$)", target):
            continue
        path = re.sub(r"\\([0-7]{3})", lambda m: chr(int(m[1], 8)), target)
        # Btrfs can assign each subvolume its own synthetic device number.
        key = source if fmt == "btrfs" else dev
        mounts.append((len(path), path, key, dev, fmt))
    disks, seen = [], set()
    for _, path, key, dev, fmt in sorted(mounts):
        if key in seen:
            continue
        removable = _removable(dev)
        # Never publish personal directory names, disk labels or device paths.
        name = path if _NAMES.fullmatch(path) else (
            "Removable" if removable else "Volume") + f" {len(disks) + 1}"
        disk = volume(path, name, fmt, removable)
        if not disk:
            continue
        disks.append(disk)
        seen.add(key)
        if len(disks) == MAX_DISKS:
            break
    return disks


def volume(path, name, fmt, removable):
    try:
        stat = os.statvfs(path)
    except OSError:
        return None
    unit = stat.f_frsize or stat.f_bsize
    total = stat.f_blocks * unit
    if not (0 < total <= MAX_BYTES):
        return None
    free = max(0, min(total, stat.f_bfree * unit))
    available = max(0, min(free, stat.f_bavail * unit))
    return dict(name=name, format=fmt, removable=removable,
                total=total, available=available, free=free)


def local():
    memory, swap, disks = None, None, []
    try:
        memory, swap = _ram(Path("/proc/meminfo").read_text())
    except OSError:
        pass
    try:
        disks = _volumes(Path("/proc/self/mountinfo").read_text(errors="surrogateescape"))
    except OSError:
        pass
    return validate(dict(version=1, memory=memory, swap=swap, disks=disks, cpu=_cpu()))


def _last_seen(value):
    try:
        stamp = int(datetime.fromisoformat(value.replace("Z", "+00:00")).timestamp() * 1000)
        return stamp if stamp > 0 else None
    except (AttributeError, TypeError, ValueError, OverflowError, OSError):
        return None


def inventory(status, owner):
    """Return only the Serve owner's untagged devices, never the raw status."""
    me = status["Self"]
    uid = me["UserID"]
    if (status["BackendState"] != "Running" or me.get("Online") is not True or me.get("Tags")
            or type(uid) is not int or uid <= 0 or status["User"][str(uid)]["LoginName"] != owner):
        raise Unavailable()
    devices, addresses = {}, {}
    for node in [me, *(status.get("Peer") or {}).values()]:
        if node.get("UserID") != uid or node.get("Tags") or node.get("ShareeNode"):
            continue
        ident = node.get("ID", "")
        name = node.get("DNSName", "").split(".")[0].lower()
        platform = node.get("OS", "")
        if not _ID.fullmatch(ident) or not _LABEL.fullmatch(name):
            continue
        if ident in devices or len(devices) >= MAX_DEVICES:
            raise Unavailable()
        if not re.fullmatch(r"[a-zA-Z0-9_-]{1,20}", platform):
            platform = "other"
        online = node.get("Online") is True
        devices[ident] = dict(id=ident, name=name, os=platform, online=online,
                              lastSeen=None if online else _last_seen(node.get("LastSeen")))
        for addr in node.get("TailscaleIPs") or []:
            ip = ipaddress.ip_address(addr)
            if ip in addresses:
                raise Unavailable()
            addresses[ip] = ident
    if me["ID"] not in devices:
        raise Unavailable()
    return me["ID"], devices, addresses


def _tailscale(owner):
    try:
        result = subprocess.run(["tailscale", "status", "--json"], stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=3, check=True)
        return inventory(json.loads(result.stdout), owner)
    except (OSError, subprocess.SubprocessError, ValueError, KeyError, AttributeError, TypeError):
        raise Unavailable() from None


class Fleet:
    """The last sample per node lives in RAM only, for at most a day."""
    def __init__(self, owner):
        self.owner = owner
        self.lock = threading.Lock()
        self.roster = None
        self.refreshed = 0
        self.samples = {}
        self.collecting = None

    def _expire(self, margin=0):
        # Monotonic catches a clock rollback. Wall time includes Linux suspend.
        now, wall = time.monotonic(), int(time.time() * 1000)
        keep = RETENTION - margin
        self.samples = {k: (t, s) for k, (t, s) in self.samples.items()
                        if 0 <= now - t < keep and 0 <= wall - s["at"] < keep * 1000}

    def cleanup(self, stop):
        # Run even when all viewers have gone away or tailscaled has stopped.
        while not stop.wait(60):
            with self.lock:
                self._expire(margin=60)

    def _caller(self, address):
        now = time.monotonic()
        self._expire()
        if self.roster is None or now - self.refreshed >= 10:
            self.roster = _tailscale(self.owner)
            self.refreshed = now
        host, devices, addresses = self.roster
        self.samples = {k: v for k, v in self.samples.items() if k in devices}
        caller = addresses.get(ipaddress.ip_address(address))
        if not caller or caller == host:
            raise PermissionError()
        return caller

    def record(self, address, data):
        received, at = time.monotonic(), int(time.time() * 1000)
        sample = validate(data)
        with self.lock:
            caller = self._caller(address)
            if caller not in self.samples or self.samples[caller][0] <= received:
                self.samples[caller] = received, dict(sample, at=at)

    def authorize(self, address):
        """Check access to the read-only page without touching any disks."""
        with self.lock:
            self._caller(address)

    @staticmethod
    def _capture(result):
        current = None
        try:
            at = int(time.time() * 1000)
            current = dict(local(), at=at)
        except (OSError, ValueError):
            pass
        finally:
            result.set_result(current)

    def payload(self, address):
        # Share at most one disk worker across simultaneous viewers. A stuck
        # removable drive must never hold up uploads or spawn more disk workers.
        with self.lock:
            caller = self._caller(address)
            if self.collecting is None or self.collecting.done():
                self.collecting = Future()
                threading.Thread(target=self._capture, args=(self.collecting,), daemon=True).start()
            result = self.collecting
        try:
            current = result.result(timeout=1)
        except TimeoutError:
            current = None
        with self.lock:
            if self._caller(address) != caller:
                raise PermissionError()
            host, devices, _ = self.roster
            rows = []
            for ident, device in devices.items():
                sample = current if ident == host else self.samples.get(ident, (0, None))[1]
                rows.append(dict(device, sample=sample))
        packet = dict(version=1, generatedAt=int(time.time() * 1000), selfId=host,
                      viewerId=caller, devices=rows)
        body = json.dumps(packet, allow_nan=False, separators=(",", ":")).encode()
        if len(body) > MAX_FEED:
            raise Unavailable()
        return body
