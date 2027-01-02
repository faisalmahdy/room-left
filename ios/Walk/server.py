#!/usr/bin/env python3
"""A stand-in for a Room Left server, so the app can sync on a simulator.

It answers /v1/usage, /v1/usage/refresh and /v1/capacity over HTTPS with
made-up accounts and machines, in the shapes the real server sends. While the
flag file exists it answers 503, as a server that cannot be reached would.

  server.py <certificate> <key> <port> <flag file>
"""
import json
import os
import ssl
import sys
import time
from datetime import datetime, timedelta, timezone
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

HOUR = 3_600_000
ZONE = 7 * 3600  # the server's own clock, seven hours ahead of UTC
GIB = 1 << 30


def stamp(ms):
    return datetime.fromtimestamp(ms / 1000, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def usage(now):
    at = now - 20_000
    renews = (datetime.now(timezone(timedelta(seconds=ZONE))) + timedelta(days=2)).strftime("%Y-%m-%d")
    return {
        "version": 1, "serverVersion": "0.9.15", "automatic": True,
        "providers": {
            "claude": {"checkedAt": at, "offsetSecs": ZONE, "report": {
                "num_turns": 0, "usage": {"input_tokens": 0, "output_tokens": 0},
                "result": "Claude Max\nCurrent session: 32% used · resets 6am\n"
                          "Current week (all models): 57% used\nCurrent week (Fable): 91% used"}},
            "claude-work": {"checkedAt": at, "offsetSecs": ZONE, "label": "Work", "report": {
                "num_turns": 0, "usage": {"input_tokens": 0, "output_tokens": 0},
                "result": "Claude Pro\nCurrent session: 4% used\nCurrent week (all models): 12% used"}},
            "codex": {"checkedAt": at, "offsetSecs": ZONE, "report": {"id": 8, "result": {"rateLimits": {
                "planType": "plus",
                "primary": {"usedPercent": 52, "windowDurationMins": 300, "resetsAt": (now + 2 * HOUR) // 1000},
                "secondary": {"usedPercent": 37, "windowDurationMins": 10080, "resetsAt": (now + 70 * HOUR) // 1000},
                "credits": {"balance": "218", "hasCredits": True}}}}},
            "codex-work": {"checkedAt": at, "offsetSecs": ZONE, "label": "Work", "report": {"id": 8, "result": {
                "rateLimits": {"planType": "team", "primary": {
                    "usedPercent": 100, "windowDurationMins": 300, "resetsAt": (now + HOUR // 2) // 1000}}}}},
            "grok": {"checkedAt": at, "offsetSecs": ZONE, "report": {"id": 2, "result": {
                "subscriptionTier": "SuperGrok", "onDemandEnabled": True, "config": {
                    "currentPeriod": {"type": "WEEKLY", "end": stamp(now + 52 * HOUR)},
                    "creditUsagePercent": 82, "prepaidBalance": {"val": "1250"}, "onDemandCap": {"val": 1000},
                    "additionalUsageLimit": {"spent": {"val": "250"}, "state": "STATE_ACTIVE"}}}}},
            "antigravity": {"checkedAt": at, "offsetSecs": ZONE, "report": {
                "status": "SUCCESS", "num_turns": 0, "usage": {"total_tokens": 0},
                "command": {"name": "usage", "data": {"groups": [
                    {"name": "Gemini models", "buckets": [
                        {"window": "5h", "remaining_fraction": 0.87}, {"window": "weekly", "remaining_fraction": 1.0}]},
                    {"name": "Claude and GPT models", "buckets": [
                        {"window": "weekly", "remaining_fraction": 0.61, "reset_time": stamp(now + 45 * HOUR)}]}]}}}},
            "higgsfield": {"checkedAt": at, "report": {"credits": 325.5, "plan": "Pro"}},
        },
        "subscriptions": {"codex": {"kind": "monthly", "date": renews}},
    }


def fleet(now):
    def disk(name, kind, total, left):
        return {"name": name, "format": kind, "total": total * GIB, "available": int(left * GIB),
                "free": int(left * GIB), "removable": False}

    def ram(total, left):
        return {"total": total * GIB, "available": int(left * GIB)}

    return {"version": 1, "generatedAt": now, "selfId": "hub", "viewerId": "phone", "devices": [
        {"id": "phone", "name": "iphone", "os": "iOS", "online": True, "lastSeen": None, "sample": None},
        {"id": "hub", "name": "home-server", "os": "linux", "online": True, "lastSeen": None, "sample": {
            "at": now - 4000, "cpu": 12.5, "memory": ram(16, 7), "swap": ram(4, 4),
            "disks": [disk("/", "ext4", 256, 96), disk("/data", "ext4", 2000, 812)]}},
        {"id": "laptop", "name": "work-laptop", "os": "windows", "online": True, "lastSeen": None, "sample": {
            "at": now - 9000, "cpu": 71, "memory": ram(32, 2.5), "disks": [disk("C:", "NTFS", 512, 41)]}},
        {"id": "mini", "name": "mac-mini", "os": "macos", "online": True, "lastSeen": None, "sample": {
            "at": now - 6000, "cpu": 8, "memory": ram(16, 5.2), "disks": [disk("Macintosh HD", "apfs", 256, 58)]}},
        {"id": "pixel", "name": "pixel", "os": "android", "online": False, "lastSeen": now - 3 * HOUR, "sample": {
            "at": now - 3 * HOUR, "memory": ram(8, 3), "disks": []}},
    ]}


def main():
    certificate, key, port, flag = sys.argv[1], sys.argv[2], int(sys.argv[3]), sys.argv[4]

    class Handler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def answer(self, code, body=None):
            data = b"" if body is None else json.dumps(body).encode()
            self.send_response(code)
            if body is not None:
                self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.end_headers()
            self.wfile.write(data)

        def asked(self):
            self.rfile.read(int(self.headers.get("Content-Length") or 0))
            if os.path.exists(flag):
                self.answer(503)
                return None
            return int(time.time() * 1000)

        def do_GET(self):
            now = self.asked()
            if now is None:
                return
            if self.path == "/v1/usage":
                self.answer(200, usage(now))
            elif self.path == "/v1/capacity":
                self.answer(200, fleet(now))
            else:
                self.answer(404)

        def do_POST(self):
            if self.asked() is None:
                return
            # A real check takes a while: the app is told to come back for the answer.
            if self.path == "/v1/usage/refresh":
                self.answer(202, {"refreshInProgress": True})
            else:
                self.answer(404)

        def do_PUT(self):
            if self.asked() is None:
                return
            self.answer(204 if self.path == "/v1/capacity" else 404)

    server = ThreadingHTTPServer(("127.0.0.1", port), Handler)
    secure = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    secure.load_cert_chain(certificate, key)
    server.socket = secure.wrap_socket(server.socket, server_side=True)
    server.serve_forever()


if __name__ == "__main__":
    main()
