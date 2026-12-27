"""Write a self-contained installer from the reviewed sources, without downloading anything."""
from pathlib import Path
import sys
import zipfile


def build():
    root = Path(__file__).resolve().parent
    files = {name: (root / name).read_text(encoding="utf-8")
             for name in ("server.py", "check.py", "accounts.py", "capacity.py", "devices.html", "install.sh")}
    return """#!/bin/sh
# Room Left Linux server. Run as the signed-in account without sudo.
# GPL-3.0-only  https://github.com/faisalmahdy/room-left
set -eu
umask 077
exec python3 -I - "$@" <<'ROOM_LEFT_BUNDLE'
from pathlib import Path
import sys, subprocess, tempfile
with tempfile.TemporaryDirectory(prefix="room-left-installer-") as tmp:
    for name, source in %s.items():
        (Path(tmp) / name).write_text(source, encoding="utf-8")
    sys.exit(subprocess.call(["sh", str(Path(tmp) / "install.sh"), *sys.argv[1:]]))
ROOM_LEFT_BUNDLE
""" % ascii(files)


def reporter(target):
    """One portable client. No provider code, addresses or account data."""
    root = Path(__file__).resolve().parent
    with zipfile.ZipFile(target, "w", compression=zipfile.ZIP_DEFLATED) as app:
        app.write(root / "capacity.py", "capacity.py")
        app.write(root / "report.py", "__main__.py")


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "--reporter":
        reporter(sys.argv[2])
    elif len(sys.argv) == 2:
        Path(sys.argv[1]).write_text(build(), encoding="utf-8", newline="\n")
    else:
        sys.exit("Pass an installer output path or --reporter RoomLeft-Reporter.pyz")
