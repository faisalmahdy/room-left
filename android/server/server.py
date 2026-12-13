"""Read-only, loopback-only service behind an identity-checking Tailscale Serve proxy."""
import argparse
from datetime import datetime
from functools import partial
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import sys
import threading

# The service runs python3 -I so it cannot accidentally import from the current directory.
sys.path.insert(0, str(Path(__file__).resolve().parent))
import check


class Readings:
    def __init__(self, providers, state):
        self.state = state
        self.lock = threading.Lock()
        self.rows = {name: {"error": "pending"} for name in providers}

    def update(self, name):
        pause = self.state / (name + ".paused")
        if pause.exists():
            row = {"error": "spent"}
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

    def watch(self, name, stop):
        while not stop.is_set():
            try:
                error = self.update(name)
            except Exception:
                # In particular, do not retry on failure to write a pause marker.
                with self.lock:
                    self.rows[name] = {"error": "failed"}
                return
            if error == "spent":
                return
            stop.wait(1800 if error in ("missing", "signed_out") else 300)

    def payload(self):
        with self.lock:
            return json.dumps({"version": 1, "providers": self.rows},
                              allow_nan=False, separators=(",", ":")).encode()


class Usage(BaseHTTPRequestHandler):
    def __init__(self, *args, owner, readings, **kwargs):
        self.owner = owner
        self.readings = readings
        super().__init__(*args, **kwargs)

    def setup(self):
        super().setup()
        self.connection.settimeout(5)

    def log_message(self, *_):
        pass

    def do_GET(self):
        # Serve strips user-supplied identity headers. Never expose this port beyond loopback.
        if self.headers.get_all("Tailscale-User-Login") != [self.owner]:
            self.send_error(403)
            return
        if self.path != "/v1/usage":
            self.send_error(404)
            return
        body = self.readings.payload()
        self.send_response(200)
        self.send_header("Cache-Control", "private, no-store")
        self.send_header("Content-Type", "application/json")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--owner", required=True, help="Exact Tailscale account login for the phone")
    parser.add_argument("--providers", required=True, help="Comma-separated list of enabled CLI checks")
    args = parser.parse_args()
    enabled = args.providers.split(",")
    if not args.owner.strip() or not set(enabled) <= check.COMMANDS.keys():
        parser.error("Supply the owner login and a subset of " + ", ".join(check.COMMANDS))
    state = Path.home() / ".local/state/room-left"
    state.mkdir(mode=0o700, parents=True, exist_ok=True)
    readings = Readings(enabled, state)
    handler = partial(Usage, owner=args.owner, readings=readings)
    stop = threading.Event()
    with ThreadingHTTPServer(("127.0.0.1", 38761), handler) as server:
        for provider in list(readings.rows):
            threading.Thread(target=readings.watch, args=(provider, stop), daemon=True).start()
        try:
            server.serve_forever()
        finally:
            stop.set()


if __name__ == "__main__":
    main()
