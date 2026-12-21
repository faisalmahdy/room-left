"""Manage local subscriptions. Only nicknames and slot names accompany the readings."""
import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent))
import check

MAX_EXTRA = 4
DEFAULT = "default"
NAMES = {"codex": "Codex", "claude": "Claude", "grok": "Grok", "antigravity": "Antigravity"}
# Keep the existing Codex file, slots and CLI homes exactly where they were.
FILES = {provider: provider + "-accounts.json" for provider in NAMES}
CONFIG = FILES["codex"]
LOGIN = {"codex": ("login", "--device-auth"), "grok": ("login", "--device-auth"),
         "claude": ("auth", "login"), "antigravity": ("login", "--no-browser")}
STATUS = {"codex": ("login", "status"), "claude": ("auth", "status"),
          "antigravity": ("login", "--status")}


def nickname(value):
    if not isinstance(value, str):
        raise ValueError("Use a nickname.")
    value = value.strip()
    letters = [c.isalpha() or c.isdecimal() for c in value]
    if (len(value) > 24 or not any(letters)
            or any(not ok and c not in " ._-()" for c, ok in zip(value, letters))):
        raise ValueError("Use a short nickname (1–24 characters), without email or path details.")
    return value


def slot(value):
    if not re.fullmatch(r"[a-z0-9][a-z0-9_-]{0,31}", value):
        raise ValueError("Use 1–32 lowercase letters, numbers, hyphens or underscores for the slot.")
    return value


def validate(profiles, provider="codex"):
    if not isinstance(profiles, dict) or len(profiles.keys() - {DEFAULT}) > MAX_EXTRA:
        raise ValueError("Room Left supports four additional subscriptions in total.")
    labels = set()
    homes = {Path.home().resolve(), (Path.home() / ("." + provider)).resolve()}
    variable = check.PROFILE_VARS.get(provider)
    if variable and os.environ.get(variable):
        homes.add(Path(os.environ[variable]).resolve())
    for name, profile in profiles.items():
        slot(name)
        required = {"label"} if name == DEFAULT else {"label", "home"}
        if not isinstance(profile, dict) or profile.keys() != required:
            raise ValueError("Invalid profile.")
        label = nickname(profile["label"])
        if label.casefold() in labels:
            raise ValueError("Choose distinct nicknames.")
        labels.add(label.casefold())
        profile["label"] = label
        if name == DEFAULT:
            continue
        if not isinstance(profile["home"], str):
            raise ValueError("Invalid profile directory.")
        home = Path(profile["home"])
        if (not home.is_absolute() or not home.is_relative_to(Path.home().resolve())
                or home.resolve() != home or home in homes):
            raise ValueError("Choose a separate profile under your user directory.")
        homes.add(home)
    return profiles


def load(state, provider="codex"):
    try:
        config = (state / FILES[provider]).read_text(encoding="utf-8")
    except FileNotFoundError:
        return {}
    profiles = validate(json.loads(config), provider)
    if provider != "codex":
        for name, profile in profiles.items():
            if name != DEFAULT and Path(profile["home"]) != state / provider / name:
                raise ValueError("Expected an isolated Room Left profile.")
    return profiles


def save(state, profiles, provider="codex"):
    content = json.dumps(validate(profiles, provider), indent=2)
    with tempfile.NamedTemporaryFile(mode="w", dir=state, delete=False) as tmp:
        tmp.write(content)
    os.replace(tmp.name, state / FILES[provider])


def signed_in(home, *, provider="codex", login=False, adding=False):
    cli = shutil.which(check.COMMANDS[provider][0])
    if not cli:
        raise ValueError(f"Install {NAMES[provider]} CLI before adding an account.")
    with tempfile.TemporaryDirectory(prefix="roomleft-") as cwd:
        env = check.environment(home, provider)
        if provider == "antigravity":
            if not check.agy_supports_profiles(cli, cwd, env):
                raise ValueError("Use Antigravity CLI 1.5.16 or later for separate logins.")
            if adding:
                # Do not overwrite a global keyring login if isolation is unavailable.
                probe = subprocess.run([cli, *STATUS[provider]], cwd=cwd, env=env, timeout=20,
                                       stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                                       stderr=subprocess.STDOUT)
                if probe.returncode != 1 or not re.search(
                        rb"\bnot (?:signed|logged) in\b", probe.stdout, re.I):
                    raise ValueError("Could not confirm an empty Antigravity profile. Choose a fresh slot.")
        if provider == "grok" and (home / "auth.json").is_symlink():
            raise ValueError("This Grok profile redirects its sign-in file.")
        if login:
            # Only the provider's interactive command can display its sign-in flow.
            result = subprocess.run([cli, *LOGIN[provider]], cwd=cwd, env=env)
            if result.returncode:
                raise ValueError("Sign-in did not finish. The account list is unchanged.")
        if provider == "grok":
            confirmed = check.grok_signed_in(home)
        else:
            status = subprocess.run([cli, *STATUS[provider]], cwd=cwd, env=env, timeout=20,
                                    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL,
                                    stderr=subprocess.DEVNULL)
            confirmed = status.returncode == 0
        if not confirmed:
            raise ValueError("Could not confirm this profile's login. The account list is unchanged.")


def change(state, args):
    provider = args.provider
    profiles = load(state, provider)
    if args.command == "list":
        print("default  " + profiles.get(DEFAULT, {}).get("label", NAMES[provider]))
        for name, profile in profiles.items():
            if name != DEFAULT:
                print(name + "  " + profile["label"])
        return False

    name = slot(args.slot)
    directory = state / provider / name
    if args.command == "add":
        if name == DEFAULT or name in profiles:
            raise ValueError("This slot already exists. Choose another slot or use rename.")
        if args.home is not None and provider != "codex":
            raise ValueError("Only Codex supports importing an existing home.")
        # Count inactive providers too, so re-enabling one never evicts a slot.
        existing = [p["home"] for key in FILES for n, p in load(state, key).items() if n != DEFAULT]
        if len(existing) >= MAX_EXTRA:
            raise ValueError("Room Left supports four additional subscriptions in total.")
        home = args.home if args.home is not None else directory
        if str(home) in existing:
            raise ValueError("This profile is already in use.")
        profiles[name] = {"label": nickname(args.label or name), "home": str(home)}
        validate(profiles, provider)
        if args.home is None:
            directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        elif not home.is_dir():
            raise ValueError("Choose an existing, signed-in Codex home.")
        signed_in(home, provider=provider, login=args.home is None, adding=True)
    elif args.command == "rename" and (name == DEFAULT or name in profiles):
        profiles.setdefault(name, {})["label"] = nickname(args.label)
    elif name == DEFAULT or name not in profiles:
        raise ValueError("Choose an additional account from the list.")
    elif args.command == "remove":
        del profiles[name]
    elif args.command == "login":
        if Path(profiles[name]["home"]) != directory:
            raise ValueError("Sign in again using the application that manages this Codex home.")
        directory.mkdir(mode=0o700, parents=True, exist_ok=True)
        signed_in(directory, provider=provider, login=True)
    save(state, profiles, provider)
    return True


def parse(argv):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--provider", choices=NAMES, default="codex")
    commands = parser.add_subparsers(dest="command", required=True)
    commands.add_parser("list", help="List only local slot names and nicknames")
    add = commands.add_parser("add", help="Add a subscription with a new slot, e.g. add work Work")
    add.add_argument("slot")
    add.add_argument("label", nargs="?")
    add.add_argument("--home", type=Path, help="Absolute path to an existing signed-in Codex home")
    rename = commands.add_parser("rename", help="Change a nickname, e.g. rename default Personal")
    rename.add_argument("slot")
    rename.add_argument("label")
    commands.add_parser("login", help="Sign in again on a Room Left profile").add_argument("slot")
    commands.add_parser("remove", help="Stop tracking a profile without deleting its sign-in").add_argument("slot")
    for command in commands.choices.values():
        command.add_argument("--provider", choices=NAMES, default=argparse.SUPPRESS)
    return parser.parse_args(argv)


def main():
    args = parse(sys.argv[1:])
    if not sys.platform.startswith("linux") or os.geteuid() == 0:
        raise SystemExit("Run as the Linux user who installed Room Left, without sudo.")
    import fcntl
    os.umask(0o077)
    state = Path.home() / ".local/state/room-left"
    try:
        env = (Path.home() / ".local/share/room-left/service.env").read_text()
        providers = re.search(r"^ROOMLEFT_PROVIDERS=(.+)$", env, re.M)
        if not providers or args.provider not in providers[1].split(","):
            raise SystemExit(f"Enable {args.provider} in the Room Left server's provider list first.")
        state.mkdir(mode=0o700, parents=True, exist_ok=True)
        with (state / "codex-accounts.lock").open("a") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            if not change(state, args):
                return
    except (OSError, subprocess.SubprocessError, RuntimeError, json.JSONDecodeError):
        raise SystemExit("Check the Room Left installation and account settings.") from None
    except ValueError as error:
        raise SystemExit(str(error)) from None
    try:
        subprocess.run(["systemctl", "--user", "try-restart", "room-left.service"],
                       check=True, timeout=45)
    except (OSError, subprocess.SubprocessError):
        raise SystemExit("Saved. Run systemctl --user restart room-left.service to apply.") from None
    print("Saved. Sync Room Left on your phone after the next check.")


if __name__ == "__main__":
    main()
