"""Loopback-only usage and capacity service behind an identity-checking Tailscale Serve proxy."""
import argparse
from base64 import b64encode
from datetime import datetime
from functools import partial
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import sys
import threading
import time

# The service runs python3 -I so it cannot accidentally import from the current directory.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import accounts
import capacity
import check


def dashboard():
    # One self-contained page. Permit only the shipped stylesheet and script.
    page = Path(__file__).with_name("devices.html").read_text(encoding="utf-8")
    policy = ["default-src 'none'", "base-uri 'none'", "connect-src 'self'",
              "frame-ancestors 'none'", "form-action 'none'", "img-src data:"]
    for tag in ("style", "script"):
        source = page.split(f"<{tag}>", 1)[1].split(f"</{tag}>", 1)[0]
        digest = b64encode(hashlib.sha256(source.encode()).digest()).decode()
        policy.append(f"{tag}-src 'sha256-{digest}'")
    return page.encode(), "; ".join(policy)


PAGE, POLICY = dashboard()
REFRESH_WAIT = 3
REFRESH_COOLDOWN = 30


def automatic_mode(root):
    # Older managed units used scheduled checks and have no refresh-mode file.
    path = root / "refresh-mode"
    try:
        mode = path.read_text(encoding="ascii").strip()
    except FileNotFoundError:
        return True
    if mode not in ("automatic", "manual"):
        raise SystemExit("Choose --manual or --automatic when upgrading Room Left.")
    return mode == "automatic"


class Readings:
    def __init__(self, providers, state, *, automatic=True):
        self.state = state
        self.lock = threading.Condition()
        self.automatic = automatic and bool(providers)
        self.running = set()
        self.blocked = set()
        self.next_refresh = 0
        self.rows = {name: {"error": "pending"} for name in providers}
        self.labels = {}
        self.homes = {}
        for provider in accounts.FILES:
            if provider not in self.rows:
                continue
            try:
                profiles = accounts.load(state, provider)
            except (OSError, ValueError, RuntimeError):
                print(f"Could not load profiles. Check {accounts.FILES[provider]}.", file=sys.stderr)
                continue
            for slot, profile in profiles.items():
                name = provider if slot == accounts.DEFAULT else f"{provider}-{slot}"
                if slot != accounts.DEFAULT:
                    home = Path(profile["home"])
                    if len(self.homes) >= accounts.MAX_EXTRA or any(
                            path == home for _, path in self.homes.values()):
                        print("Ignoring excess or duplicate account directory.", file=sys.stderr)
                        continue
                    self.homes[name] = provider, home
                    self.rows[name] = {"error": "pending"}
                self.labels[name] = profile["label"]

    def update(self, name):
        pause = self.state / (name + ".paused")
        if pause.exists():
            row = {"error": "spent"}
        else:
            if name in self.homes:
                provider, home = self.homes[name]
                result = check.collect(provider, home=home)
            else:
                result = check.collect(name)
            when = datetime.now().astimezone()
            if result.get("error") == "spent":
                # Never automatically retry a check that started a turn. Persist across restarts.
                pause.touch(mode=0o600)
            row = result if "error" in result else {
                "checkedAt": int(when.timestamp() * 1000),
                "offsetSecs": int(when.utcoffset().total_seconds()),
                "report": result,
            }
        with self.lock:
            self.rows[name] = row
        return row.get("error")

    def start(self, stop):
        if self.automatic:
            with self.lock:
                self._launch(stop)

    def _launch(self, stop):
        # Register the whole batch before exposing its status to another request.
        for name in self.rows.keys() - self.blocked:
            self.running.add(name)
            try:
                threading.Thread(target=self.watch, args=(name, stop), daemon=True).start()
            except RuntimeError:
                self.running.remove(name)
                self.rows[name] = {"error": "failed"}

    def watch(self, name, stop):
        # A manual check has no repeat timer. Automatic checks retain per-slot backoff.
        while True:
            try:
                error = self.update(name)
            except Exception:
                # In particular, do not retry on failure to write a pause marker.
                with self.lock:
                    self.rows[name] = {"error": "failed"}
                    self.blocked.add(name)
                error = "spent"
            with self.lock:
                self.running.discard(name)
                if not self.running:
                    self.next_refresh = time.monotonic() + REFRESH_COOLDOWN
                    self.lock.notify_all()
            if error == "spent" or stop is None:
                return
            if stop.wait(1800 if error in ("missing", "signed_out", "choose_workspace") else 300):
                return
            with self.lock:
                self.running.add(name)

    def refresh(self):
        with self.lock:
            if not self.automatic and not self.running and time.monotonic() >= self.next_refresh:
                self._launch(None)
            self.lock.wait_for(lambda: not self.running, timeout=REFRESH_WAIT)
            return self.payload(), 202 if self.running else 200

    def payload(self):
        with self.lock:
            providers = {name: {**row, "label": self.labels[name]} if name in self.labels else row
                         for name, row in self.rows.items()}
            # Keep the wire schema independent of the installed reader version.
            return json.dumps({"version": 1, "serverVersion": check.VERSION, "providers": providers,
                               "subscriptions": accounts.subscriptions(self.state, providers),
                               "automatic": self.automatic, "refreshInProgress": bool(self.running)},
                              allow_nan=False, separators=(",", ":")).encode()


class Usage(BaseHTTPRequestHandler):
    def __init__(self, *args, owner, readings, fleet=None, **kwargs):
        self.owner = owner
        self.readings = readings
        self.fleet = fleet
        super().__init__(*args, **kwargs)

    def setup(self):
        super().setup()
        self.connection.settimeout(5)

    def log_message(self, *_):
        pass

    def reply(self, body, status=200, *, html=False):
        self.send_response(status)
        self.send_header("Cache-Control", "private, no-store")
        self.send_header("Content-Type", "text/html; charset=utf-8" if html else "application/json")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Cross-Origin-Resource-Policy", "same-origin")
        if html:
            self.send_header("Content-Security-Policy", POLICY)
            self.send_header("X-Frame-Options", "DENY")
            self.send_header("Referrer-Policy", "no-referrer")
            self.send_header("Permissions-Policy", "camera=(), microphone=(), geolocation=()")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def owner_request(self):
        # Serve replaces identity headers. Never expose this port beyond loopback.
        return (self.headers.get_all("Tailscale-User-Login") == [self.owner]
                and "Tailscale-Funnel-Request" not in self.headers)

    def do_GET(self):
        if not self.owner_request():
            self.send_error(403)
        elif self.path == "/v1/usage":
            self.reply(self.readings.payload())
        elif self.path in ("/", "/devices", "/v1/capacity") and self.fleet:
            self.devices(upload=False)
        else:
            self.send_error(404)

    def do_PUT(self):
        if not self.owner_request():
            self.send_error(403)
        elif self.path == "/v1/capacity" and self.fleet:
            self.devices(upload=True)
        else:
            self.send_error(404)

    def do_POST(self):
        if not self.owner_request():
            return self.send_error(403)
        if self.path != "/v1/usage/refresh" or not self.fleet:
            return self.send_error(404)
        # A native app action only. No forms, browser fetches or request payloads.
        if (self.headers.get_all("X-Room-Left-Refresh") != ["1"]
                or any(key in self.headers for key in ("Origin", "Sec-Fetch-Site", "Cookie"))):
            return self.send_error(403)
        if (self.headers.get_all("Content-Length") != ["0"] or
                "Transfer-Encoding" in self.headers or "Content-Encoding" in self.headers):
            return self.send_error(400)
        self.devices(refresh=True)

    def devices(self, upload=False, *, refresh=False):
        # Only the HTTPS proxy can identify a device. Reject multiple addresses,
        # forwarded chains and client-supplied IDs, even for the right login.
        forwarded = self.headers.get_all("X-Forwarded-For", [])
        if (self.headers.get_all("X-Forwarded-Proto") != ["https"] or len(forwarded) != 1
                or "," in forwarded[0]):
            return self.send_error(403)
        try:
            if refresh:
                self.fleet.authorize(forwarded[0])
                return self.reply(*self.readings.refresh())
            if not upload:
                if self.path in ("/", "/devices"):
                    self.fleet.authorize(forwarded[0])
                    return self.reply(PAGE, html=True)
                return self.reply(self.fleet.payload(forwarded[0]))
            if ("Transfer-Encoding" in self.headers or "Content-Encoding" in self.headers
                    or len(self.headers.get_all("Content-Type", [])) != 1
                    or self.headers.get_content_type() != "application/json"):
                return self.send_error(415)
            lengths = self.headers.get_all("Content-Length", [])
            if len(lengths) != 1 or not lengths[0].isascii() or not lengths[0].isdecimal():
                return self.send_error(411)
            length = int(lengths[0])
            if not 0 < length <= capacity.MAX_REPORT:
                return self.send_error(413)
            body = self.rfile.read(length)
            if len(body) != length:
                return self.send_error(400)
            self.fleet.record(forwarded[0], json.loads(body))
            self.send_response(204)
            self.send_header("Cache-Control", "private, no-store")
            self.end_headers()
        except PermissionError:
            self.send_error(403)
        except (ValueError, RecursionError):
            self.send_error(400)
        except capacity.Unavailable:
            self.send_error(503)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--version", action="version", version=f"Room Left server {check.VERSION} (Devices v1)")
    parser.add_argument("--owner", required=True, help="Exact Tailscale account login for your devices")
    parser.add_argument("--providers", required=True, help="Comma-separated list of enabled CLI checks or none")
    args = parser.parse_args()
    enabled = [] if args.providers == "none" else args.providers.split(",")
    if (not args.owner.strip() or not set(enabled) <= check.COMMANDS.keys()
            or len(enabled) != len(set(enabled))):
        parser.error("Supply the owner login and a subset of " + ", ".join(check.COMMANDS))
    state = Path.home() / ".local/state/room-left"
    state.mkdir(mode=0o700, parents=True, exist_ok=True)
    readings = Readings(enabled, state, automatic=automatic_mode(Path(__file__).resolve().parent))
    fleet = capacity.Fleet(args.owner)
    handler = partial(Usage, owner=args.owner, readings=readings, fleet=fleet)
    stop = threading.Event()
    with ThreadingHTTPServer(("127.0.0.1", 38761), handler) as server:
        threading.Thread(target=fleet.cleanup, args=(stop,), daemon=True).start()
        readings.start(stop)
        try:
            server.serve_forever()
        finally:
            stop.set()


if __name__ == "__main__":
    main()
