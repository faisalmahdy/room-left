#!/bin/sh
# Run as the Linux user whose AI tools are signed in, without sudo.
set -eu
umask 077
exec python3 -I - "$0" "$@" <<'PY'
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time

PORT = 38761
TARGET = f"http://127.0.0.1:{PORT}"
UNIT = "room-left.service"
SOURCES = ("check.py", "accounts.py", "capacity.py", "devices.html", "server.py")
PROVIDERS = {"codex": "codex", "claude": "claude", "grok": "grok", "antigravity": "agy",
             "higgsfield": "higgsfield"}
CONFLICT = "A Serve or Funnel route conflicts with Room Left. Check ports 8443 and 38761."
SYSTEMD = "Cannot manage the user service. Run in a signed-in Linux session with systemd --user."
TAILSCALE = ("Cannot manage Tailscale Serve. Check Tailscale sign-in, HTTPS enablement and "
             "your permission to configure Serve. Ask your administrator if needed.")

SERVICE = """# Managed by Room Left
[Unit]
Description=Room Left usage and device readings

[Service]
Type=exec
WorkingDirectory=%h/.local/share/room-left
EnvironmentFile=%h/.local/share/room-left/service.env
ExecStart=/usr/bin/env python3 -I %h/.local/share/room-left/server.py --owner ${ROOMLEFT_OWNER} --providers ${ROOMLEFT_PROVIDERS}
Restart=on-failure
RestartSec=15
UMask=0077

[Install]
WantedBy=default.target
"""


def run(*cmd, problem=SYSTEMD):
    # Keep CLI output private. Status data includes the owner and tailnet peers.
    try:
        return subprocess.run(cmd, stdin=subprocess.DEVNULL, capture_output=True,
                              text=True, check=True, timeout=40).stdout.strip()
    except (OSError, subprocess.SubprocessError, UnicodeError):
        raise SystemExit(problem) from None


def systemctl(*args):
    return run("systemctl", "--user", *args)


def status(*cmd):
    return json.loads(run("tailscale", *cmd, "status", "--json", problem=TAILSCALE))


def identity(data):
    node = data.get("Self") or {}
    if data.get("BackendState") != "Running" or node.get("Online") is not True:
        raise SystemExit("Connect this host to Tailscale first.")
    uid = str(node.get("UserID", ""))
    profile = (data.get("User") or {}).get(uid) or {}
    owner = profile.get("LoginName", "")
    if (node.get("Tags") or not uid.isdigit() or int(uid) == 0 or
            not re.fullmatch(r"[a-zA-Z0-9_][a-zA-Z0-9_.+@-]*", owner)):
        raise SystemExit("Use an untagged, user-owned host with a known Tailscale login.")
    host = node.get("DNSName", "").rstrip(".").lower()
    if not re.fullmatch(r"[a-z0-9-]+\.[a-z0-9-]+\.ts\.net", host):
        raise SystemExit("Enable MagicDNS and HTTPS for this host before installing.")
    return owner, host + ":8443"


def existing_route(config, address):
    # Null is the normal response for a tailnet with no Serve config yet.
    if config is None:
        return False
    if not isinstance(config, dict) or config.keys() - {
        "TCP", "Web", "AllowFunnel", "Foreground", "Services", "ETag"
    }:
        raise SystemExit("Unrecognized Serve configuration. Check tailscale serve status --json.")
    tcp = config.get("TCP", {})
    web = config.get("Web", {})
    expected = {"Handlers": {"/": {"Proxy": TARGET}}}
    owns = tcp.get("8443") == {"HTTPS": True} and web.get(address) == expected
    if "8443" in tcp and not owns:
        raise SystemExit(CONFLICT)
    for name, route in web.items():
        if name == address and owns:
            continue
        if name.endswith(":8443") or f":{PORT}" in json.dumps(route):
            raise SystemExit(CONFLICT)
    if f":{PORT}" in json.dumps(tcp):
        raise SystemExit(CONFLICT)
    if any(k.endswith(":8443") and v for k, v in config.get("AllowFunnel", {}).items()):
        raise SystemExit(CONFLICT)
    for key in ("Foreground", "Services"):
        for nested in config.get(key, {}).values():
            if existing_route(nested, address):
                raise SystemExit(CONFLICT)
    return owns


def write(path, content):
    with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as tmp:
        tmp.write(content)
    os.replace(tmp.name, path)


def environment(owner, providers, path):
    if any(c in path for c in "\r\n") or any(not p.startswith("/") for p in path.split(":")):
        raise SystemExit("Use an absolute PATH without empty entries or line breaks.")
    escaped = re.sub(r'(["\\$`])', r'\\\1', path)
    return f'PATH="{escaped}"\nROOMLEFT_OWNER={owner}\nROOMLEFT_PROVIDERS={providers}\n'.encode()


def wait_ready():
    for _ in range(40):
        try:
            with socket.create_connection(("127.0.0.1", PORT), timeout=.25):
                systemctl("is-active", "--quiet", UNIT)
                return
        except OSError:
            time.sleep(.25)
    raise SystemExit("Room Left did not start. Check systemctl --user status room-left.service.")


def with_higgsfield(content):
    """Edit only the exact provider assignment written by this installer."""
    lines = content.splitlines(keepends=True)
    assignments = [i for i, line in enumerate(lines) if re.match(rb"[ \t]*ROOMLEFT_PROVIDERS[ \t]*=", line)]
    invalid = "Check ROOMLEFT_PROVIDERS in service.env before enabling Higgsfield."
    if len(assignments) != 1:
        raise SystemExit(invalid)
    index = assignments[0]
    match = re.fullmatch(rb"ROOMLEFT_PROVIDERS=([a-z,]+)(\r?\n)?", lines[index])
    if not match:
        raise SystemExit(invalid)
    current = match[1].decode("ascii")
    if current == "none":
        raise SystemExit("Devices-only service unchanged. Use --providers to start tracking subscriptions.")
    names = current.split(",")
    if not set(names) <= PROVIDERS.keys() or len(set(names)) != len(names):
        raise SystemExit(invalid)
    if "higgsfield" not in names:
        lines[index] = b"ROOMLEFT_PROVIDERS=" + match[1] + b",higgsfield" + (match[2] or b"")
    return b"".join(lines)


def refresh_mode(root, refresh, *, new=False):
    path = root / "refresh-mode"
    if path.is_symlink() or (path.exists() and not path.is_file()):
        raise SystemExit("Check the Room Left refresh-mode file before upgrading.")
    if refresh is None:
        # Existing units without this setting have always used scheduled checks.
        if not new and path.is_file() and path.read_bytes().strip() not in (b"automatic", b"manual"):
            raise SystemExit("Choose --manual or --automatic when upgrading Room Left.")
        if not new:
            return {}
        refresh = "manual"
    return {path: (refresh + "\n").encode("ascii")}


def upgrade(source, home, *, enable_higgsfield=False, refresh=None):
    """Replace only the managed reader. Leave the service unit, owner and proxy alone."""
    root = home / ".local/share/room-left"
    unit = home / ".config/systemd/user" / UNIT
    env = root / "service.env"
    if (root.is_symlink() or unit.is_symlink() or env.is_symlink()
            or not unit.is_file() or not env.is_file()
            or not unit.read_text().startswith("# Managed by Room Left\n")
            or any((root / name).is_symlink() for name in SOURCES)):
        raise SystemExit("No managed Room Left installation found. Use --devices-only or --providers for first setup.")
    updated = {root / name: (source / name).read_bytes() for name in SOURCES}
    updated.update(refresh_mode(root, refresh))
    original = {file: file.read_bytes() if file.exists() else None for file in updated}
    for file, content in updated.items():
        if file.suffix == ".py":
            compile(content, str(file), "exec")
        elif file.suffix == ".html" and (b"<script>" not in content or b"<style>" not in content):
            raise SystemExit("The Room Left dashboard is incomplete.")
    if enable_higgsfield:
        # Include the env edit in the same private backup and rollback as the reader.
        original[env] = env.read_bytes()
        updated[env] = with_higgsfield(original[env])
    active = systemctl("show", "--property=ActiveState", "--value", UNIT)
    if active not in ("active", "inactive", "failed"):
        raise SystemExit("Room Left is changing state. Try the upgrade again shortly.")
    if updated != original:
        # Keep local collector fixes recoverable even if the new service starts
        # successfully but a particular provider no longer works.
        backup = Path(tempfile.mkdtemp(prefix="before-upgrade-", dir=root))
        for file, content in original.items():
            if content is not None:
                write(backup / file.name, content)
        print(f"Backed up previous reader files in {backup}")
        try:
            for file, content in updated.items():
                write(file, content)
            if active == "active":
                systemctl("restart", UNIT)
                wait_ready()
        except (OSError, SystemExit):
            for file, content in original.items():
                if content is None:
                    file.unlink(missing_ok=True)
                else:
                    write(file, content)
            if active == "active":
                systemctl("restart", UNIT)
            raise SystemExit("Upgrade failed. Restored the previous Room Left files.") from None
    print("Room Left with Devices v1 is up to date. Existing connections are unchanged.")
    if refresh:
        print(f"Subscription refresh is {refresh}.")
    if enable_higgsfield:
        print("Higgsfield checks enabled. Sign in separately with the official Higgsfield CLI.")
    if active != "active":
        print("To start the reader, run systemctl --user start room-left.service.")
    print("Add a subscription with python3 -I ~/.local/share/room-left/accounts.py add work Work")


def install(source, home, providers, *, refresh=None):
    owner, address = identity(status())
    route = existing_route(status("serve"), address)
    root = home / ".local/share/room-left"
    unit = home / ".config/systemd/user" / UNIT
    managed = unit.is_file() and unit.read_text().startswith("# Managed by Room Left\n")
    if root.is_symlink() or unit.is_symlink() or (
            (unit.exists() or root.exists() or route) and not managed):
        raise SystemExit("An existing service, folder or route is not managed by this installer.")
    units = systemctl("list-unit-files", "--no-legend", "--no-pager", UNIT)
    if units and not managed:
        raise SystemExit("Another user service already has the name room-left.service.")
    path = os.environ["PATH"]
    local_bin = str(home / ".local/bin")
    if local_bin not in path.split(":"):
        path += ":" + local_bin
    env = environment(owner, providers, path)
    mode = refresh_mode(root, refresh, new=not managed)
    for name in ([] if providers == "none" else providers.split(",")):
        cli = PROVIDERS[name]
        if not shutil.which(cli, path=path):
            print(f"{cli} is missing. Install it before checking usage.", file=sys.stderr)
    files = {name: (source / name).read_bytes() for name in SOURCES}
    try:
        if not route:
            with socket.socket() as sock:
                sock.bind(("0.0.0.0", 8443))
    except OSError:
        raise SystemExit("Local port 8443 is busy. No Serve settings were changed.") from None
    if managed:
        systemctl("stop", UNIT)
    try:
        with socket.socket() as sock:
            sock.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
            sock.bind(("127.0.0.1", PORT))
    except OSError:
        raise SystemExit("Local port 38761 is busy. No Serve settings were changed.") from None
    root.mkdir(parents=True, exist_ok=True)
    unit.parent.mkdir(parents=True, exist_ok=True)
    write(unit, SERVICE.encode())
    write(root / "service.env", env)
    for file, content in mode.items():
        write(file, content)
    for name, content in files.items():
        write(root / name, content)
    systemctl("daemon-reload")
    systemctl("enable", "--now", UNIT)
    wait_ready()
    if identity(status()) != (owner, address):
        raise SystemExit("The Tailscale identity changed. Check sign-in and run the installer again.")
    if not existing_route(status("serve"), address):
        run("tailscale", "serve", "--bg", "--https=8443", TARGET, problem=TAILSCALE)
        if not existing_route(status("serve"), address):
            raise SystemExit("Could not verify private HTTPS. Check tailscale serve status.")
    print("Room Left starts at sign-in. For unattended reboots, ask your administrator "
          "to enable user lingering if needed.", file=sys.stderr)
    if providers != "none" and mode:
        print(f"Subscription refresh is {refresh or 'manual'}.", file=sys.stderr)
    print(address)


def main():
    parser = argparse.ArgumentParser(prog="sh install.sh", allow_abbrev=False)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--providers", help="Choose from " + ",".join(PROVIDERS))
    mode.add_argument("--devices-only", action="store_true", help="Track devices without starting any AI tools")
    mode.add_argument("--upgrade", action="store_true", help="Update a managed server in place")
    refresh = parser.add_mutually_exclusive_group()
    refresh.add_argument("--manual", dest="refresh", action="store_const", const="manual",
                         help="Check subscriptions on request from Android 0.3.2+ (default on first setup)")
    refresh.add_argument("--automatic", dest="refresh", action="store_const", const="automatic",
                         help="Schedule subscription checks on the server every five minutes")
    parser.add_argument("--enable-higgsfield", action="store_true",
                        help="Add Higgsfield to an existing subscription server during --upgrade")
    args = parser.parse_args(sys.argv[2:])
    if args.enable_higgsfield and not args.upgrade:
        parser.error("--enable-higgsfield requires --upgrade. For first setup, use --providers higgsfield.")
    if args.devices_only:
        args.providers = "none"
    elif not args.upgrade:
        names = args.providers.split(",")
        if not set(names) <= PROVIDERS.keys() or len(set(names)) != len(names):
            parser.error("Provide a comma-separated list of distinct supported providers.")
    if not sys.platform.startswith("linux") or sys.version_info < (3, 10) or os.geteuid() == 0:
        raise SystemExit("Run as a regular Linux user with Python 3.10+ and systemd, without sudo.")
    try:
        source = Path(sys.argv[1]).resolve().parent
        if args.upgrade:
            upgrade(source, Path.home(), enable_higgsfield=args.enable_higgsfield, refresh=args.refresh)
        else:
            install(source, Path.home(), args.providers, refresh=args.refresh)
    except (ValueError, TypeError, AttributeError, KeyError):
        raise SystemExit("Could not verify the Tailscale configuration. Check its status.") from None
    except OSError:
        raise SystemExit("Cannot install files. Check the source folder and home permissions.") from None


if __name__ == "__main__":
    main()
PY
