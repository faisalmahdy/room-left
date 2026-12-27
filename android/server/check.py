"""Read one signed-in CLI's quotas. No sign-in files, prompts, or user-supplied commands."""

from contextlib import nullcontext
import json
import os
from pathlib import Path
import queue
import re
import shutil
import signal
import stat
import struct
import subprocess
import sys
import tempfile
import threading

VERSION = "0.3.1"
TIMEOUT = 42
MAX_INPUT = 512 * 1024
MAX_OUTPUT = 48 * 1024
COMMANDS = {
    "codex": ("codex", "-c", "features.apps=false", "-c",
              "features.plugins=false", "-c", "mcp_servers={}", "app-server"),
    "grok": ("grok", "agent", "stdio"),
    "claude": ("claude", "-p", "/usage", "--no-session-persistence", "--output-format",
               "json", "--strict-mcp-config", "--tools", "", "--settings", '{"disableAllHooks":true}'),
    # agy can still start user-configured MCP servers. Enable it only on a trusted host.
    "antigravity": ("agy", "-p", "/usage", "--output-format", "json"),
    # Account status can fail even with a single personal workspace.
    "higgsfield": ("higgsfield", "workspace", "list", "--json", "--no-color"),
}
HIGGSFIELD_PLANS = {"Free", "Standby", "Basic", "Plus", "Pro", "Ultimate", "Ultra", "Creator",
                    "Team", "Enterprise", "Business"}
PROFILE_VARS = {"codex": "CODEX_HOME", "grok": "GROK_HOME", "claude": "CLAUDE_CONFIG_DIR"}
SIGN_IN = re.compile(
    r"not (?:logged|signed) in|sign in|log ?in|unauth|401|invalid api key|oauth token", re.I
)


def _failure(message):
    return {"error": "signed_out" if SIGN_IN.search(str(message)) else "failed"}


def _fields(obj, *keys):
    """Allow-list scalar fields only. Never forward arbitrary nested CLI payloads."""
    return {key: obj[key] for key in keys if key in obj and
            (type(obj[key]) in (int, float, bool) or
             isinstance(obj[key], str) and re.fullmatch(r"[a-zA-Z0-9 ._:/+()%-]{1,96}", obj[key]))}


def _limits(src):
    out = _fields(src, "limitId", "limitName", "planType")
    if type(src.get("spendControlReached")) is bool:
        out["spendControlReached"] = src["spendControlReached"]
    refusal = src.get("rateLimitReachedType")
    if refusal in ("workspace_owner_credits_depleted", "workspace_member_credits_depleted",
                   "workspace_owner_usage_limit_reached", "workspace_member_usage_limit_reached"):
        out["rateLimitReachedType"] = refusal
    cap = src.get("individualLimit")
    if isinstance(cap, dict):
        # A cap can be present even when Codex withholds the remaining percentage.
        left = cap.get("remainingPercent")
        out["individualLimit"] = ({"remainingPercent": left}
                                  if type(left) in (int, float) and 0 <= left <= 100 else {})
    for key in ("primary", "secondary"):
        if src.get(key):
            out[key] = _fields(src[key], "usedPercent", "windowDurationMins", "resetsAt")
    if src.get("credits"):
        out["credits"] = _fields(src["credits"], "hasCredits", "unlimited", "balance")
    return out


def _codex(result):
    data = {}
    if type(result.get("ordinaryUsageAllowed")) is bool:
        data["ordinaryUsageAllowed"] = result["ordinaryUsageAllowed"]
    data["rateLimits"] = _limits(result["rateLimits"])
    if result.get("rateLimitsByLimitId"):
        data["rateLimitsByLimitId"] = {
            key: _limits(group) for key, group in result["rateLimitsByLimitId"].items()
            if re.fullmatch(r"[a-zA-Z0-9._:-]{1,80}", key)
        }
    resets = result.get("rateLimitResetCredits")
    if resets:
        saved = _fields(resets, "availableCount")
        if isinstance(resets.get("credits"), list):
            ids = {}
            saved["credits"] = []
            for row in resets["credits"]:
                item = _fields(row, "status", "resetType", "expiresAt")
                if isinstance(row.get("id"), str):
                    # Preserve duplicates so the Rust reader can deduplicate without real IDs.
                    item["id"] = str(ids.setdefault(row["id"], len(ids)))
                saved["credits"].append(item)
        data["rateLimitResetCredits"] = saved
    return data


def _copy_cents(src, out, key):
    # Only a genuinely empty Cent message denotes a proto3 zero. Redacting
    # private fields from an unknown object must never turn it into a zero.
    amount = src.get(key)
    if not isinstance(amount, dict):
        return
    if not amount:
        out[key] = {}
        return
    val = amount.get("val")
    if type(val) is int or isinstance(val, str) and re.fullmatch(r"[0-9]{1,20}", val):
        if 0 <= int(val) < 2**64:
            out[key] = {"val": val}


def _grok(result):
    src = result["config"]
    config = _fields(src, "billingPeriodStart", "billingPeriodEnd", "creditUsagePercent")
    if src.get("currentPeriod"):
        config["currentPeriod"] = _fields(src["currentPeriod"], "type", "start", "end")
    for key in ("prepaidBalance", "onDemandCap", "onDemandUsed"):
        _copy_cents(src, config, key)
    if src.get("topUpMethod") == "TOP_UP_METHOD_SAVED_PAYMENT_METHOD":
        config["topUpMethod"] = src["topUpMethod"]
    extra = src.get("additionalUsageLimit")
    if isinstance(extra, dict):
        details = {}
        _copy_cents(extra, details, "spent")
        if extra.get("state") in ("STATE_ACTIVE", "STATE_LIMIT_REACHED", "STATE_DISABLED",
                                  "STATE_ENABLED", "STATE_INACTIVE", "STATE_EXHAUSTED"):
            details["state"] = extra["state"]
        reset = extra.get("resetsAt")
        if isinstance(reset, str) and re.fullmatch(
                r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}"
                r"(?:\.[0-9]{1,9})?(?:Z|[+-][0-9]{2}:[0-9]{2})",
                reset):
            details["resetsAt"] = reset
        if details:
            config["additionalUsageLimit"] = details
    # Newer Grok builds use snake_case. Keep the existing phone payload.
    tier = result.get("subscriptionTier", result.get("subscription_tier"))
    data = {**_fields({"subscriptionTier": tier}, "subscriptionTier"), "config": config}
    enabled = result.get("onDemandEnabled", result.get("on_demand_enabled"))
    if type(enabled) is bool:
        data["onDemandEnabled"] = enabled
    return data


def _rpc(provider, proc):
    def send(method, **fields):
        request = {"method": method, **fields}
        if provider == "grok":
            request["jsonrpc"] = "2.0"
        proc.stdin.write(json.dumps(request).encode() + b"\n")
        proc.stdin.flush()

    remaining = MAX_INPUT

    def reply(expected):
        nonlocal remaining
        while remaining > 0:
            line = proc.stdout.readline(remaining + 1)
            remaining -= len(line)
            if not line or remaining < 0:
                break
            try:
                message = json.loads(line)
            except ValueError:
                continue  # CLI startup messages can precede the JSON-RPC handshake.
            if not isinstance(message, dict):
                continue
            if "method" not in message and type(message.get("id")) is int and message["id"] == expected:
                return message
        raise ValueError("No reply")

    if provider == "codex":
        params = {"clientInfo": {"name": "roomleft", "title": "Room Left", "version": VERSION}}
    else:
        params = {
            "protocolVersion": 1,
            "clientCapabilities": {"fs": {"readTextFile": False, "writeTextFile": False},
                                   "terminal": False},
            "_meta": {"clientType": "roomleft", "clientVersion": VERSION,
                      "startupHints": {"nonInteractive": True, "skipGitStatus": True,
                                       "skipProjectLayout": True}},
        }
    send("initialize", id=1, params=params)
    init = reply(1)
    if "error" in init or "result" not in init:
        return _failure(init.get("error"))
    if provider == "codex":
        send("initialized")
        send("account/rateLimits/read", id=2)
    else:
        send("_x.ai/billing", id=2, params={})
    answer = reply(2)
    # Older versions only support the original method. Never retry other errors.
    error = answer.get("error")
    if provider == "grok" and isinstance(error, dict) and error.get("code") == -32601:
        send("x.ai/billing", id=3, params={})
        answer = reply(3)
    if "error" in answer:
        return _failure(answer["error"])
    data = (_codex if provider == "codex" else _grok)(answer["result"])
    return {"id": 2, "result": data}


def _claude(text):
    # Activity, projects, server names and login details are irrelevant to the phone.
    rows = []
    for line in text.splitlines():
        meter = re.fullmatch(
            r"(current (?:session|week)(?: \([a-z0-9 .+-]{1,40}\))?):\s*"
            r"(\d+(?:\.\d+)?% used)(.*)", line.strip(), re.I)
        if not meter:
            continue
        reset = re.search(r"·\s*(resets [a-z0-9,: ]+(?:\([a-z0-9/_+-]+\))?)\s*$", meter[3], re.I)
        rows.append(meter[1] + ": " + meter[2] + (" · " + reset[1] if reset else ""))
    if not rows:
        return _failure(text)
    tier = re.search(r"\bClaude (?:Max|Pro|Team|Enterprise)(?: \d+x)?\b", text, re.I)
    if tier:
        rows.append(tier[0])
    # The surrounding prose can include account or organization names.
    # Reconstruct just the known billing source for the shared parser.
    source = re.search(
        r"^[ \t]*You are currently using ((?:your )?(?:(?:Claude )?subscription|"
        r"extra usage|API (?:credits|key|usage)|prepaid credits)) to power ", text, re.M)
    if source:
        rows.append(f"You are currently using {source[1]} to power your Claude Code usage.")
    return {"result": "\n".join(rows)}


def _higgsfield(rows):
    """Return one balance. Discard workspace IDs, names, roles and account details."""
    if not isinstance(rows, list) or any(
            not isinstance(row, dict) or type(row.get("is_selected")) is not bool for row in rows):
        return {"error": "failed"}
    selected = rows if len(rows) == 1 else [row for row in rows if row["is_selected"]]
    if len(selected) != 1:
        return {"error": "choose_workspace"}
    current = selected[0]
    amount = current.get("credits")
    if type(amount) not in (int, float) or not 0 <= amount <= 3.4028234663852886e38:
        return {"error": "failed"}
    # The CLI widens single-precision credits before encoding JSON. Find the
    # shortest equivalent decimal without imposing a fixed number of cents.
    if type(amount) is float and not amount.is_integer():
        packed = struct.pack("f", amount)
        if struct.unpack("f", packed)[0] == amount:
            for digits in range(1, 10):
                candidate = float(format(amount, f".{digits}g"))
                if struct.pack("f", candidate) == packed:
                    amount = candidate
                    break
    plan = current.get("plan_type")
    plan = plan.strip().capitalize() if isinstance(plan, str) else None
    return {"credits": amount, "plan": plan if plan in HIGGSFIELD_PLANS else None}


def _workspace_report(proc):
    # Keep CLI diagnostics out of the JSON. Drain both pipes under the same
    # timeout so even a noisy CLI cannot block a read or fill unbounded memory.
    diagnostic = b""

    def read_diagnostic():
        nonlocal diagnostic
        with proc.stderr:
            diagnostic = proc.stderr.read(MAX_INPUT + 1)

    reader = threading.Thread(target=read_diagnostic, daemon=True)
    reader.start()
    raw = proc.stdout.read(MAX_INPUT + 1)
    if len(raw) > MAX_INPUT:
        return {"error": "failed"}
    reader.join()
    if len(diagnostic) > MAX_INPUT:
        return {"error": "failed"}
    if proc.wait() != 0:
        message = (diagnostic or raw).decode("utf-8", errors="replace")
        if "not authenticated" in message.lower():
            return {"error": "signed_out"}
        return _failure(message)
    return _higgsfield(json.loads(raw))


def _usage(provider, proc):
    raw = proc.stdout.read(MAX_INPUT + 1)
    if len(raw) > MAX_INPUT:
        raise ValueError("Oversize report")
    text = raw.decode("utf-8", errors="replace").strip()
    try:
        # Some releases print a banner or a trailing update notice. There must
        # still be only one JSON report, never a stream of model events.
        report, end = json.JSONDecoder().raw_decode(text, text.index("{"))
        if "{" in text[end:]:
            return {"error": "failed"}
    except ValueError:
        return _failure(text)
    usage = report.get("usage") or {}
    counters = {key: count for key, count in usage.items() if key in (
        "input_tokens", "output_tokens", "cache_creation_input_tokens",
        "cache_read_input_tokens", "thinking_tokens", "cache_read_tokens", "total_tokens",
    )}
    turns = report.get("num_turns")
    if turns or any(v for k, v in usage.items() if k.endswith("_tokens")) or report.get("total_cost_usd"):
        return {"error": "spent"}
    if report.get("is_error") or report.get("error") or proc.wait() != 0:
        return _failure(report.get("error") or report.get("result"))
    if (type(turns) is not int or not {"input_tokens", "output_tokens"} <= counters.keys()
            or any(type(count) is not int for count in counters.values())):
        return {"error": "failed"}
    if provider == "claude":
        data = _claude(report["result"])
        if "error" in data:
            return data
    else:
        command = report["command"]
        if report.get("status") != "SUCCESS" or command["name"] != "usage":
            return {"error": "failed"}
        groups = []
        for group in command["data"]["groups"]:
            buckets = [_fields(b, "window", "remaining_fraction", "reset_time")
                       for b in group["buckets"]]
            groups.append({**_fields(group, "name"), "buckets": buckets})
        data = {"status": "SUCCESS", "command": {"name": "usage", "data": {"groups": groups}}}
    return {**data, "num_turns": 0, "usage": counters}


def _stop(proc):
    if os.name == "nt":
        if proc.poll() is None:
            try:
                subprocess.run([os.path.join(os.environ["SystemRoot"], "System32", "taskkill.exe"),
                                "/PID", str(proc.pid), "/T", "/F"], timeout=2,
                               stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            except (OSError, subprocess.TimeoutExpired):
                pass
    else:
        try:
            os.killpg(proc.pid, signal.SIGKILL)
        except ProcessLookupError:
            pass
    if proc.poll() is None:
        proc.kill()
    proc.wait(timeout=2)


def environment(home=None, provider="codex"):
    """Use the same isolated environment for sign-in and every later check."""
    if provider == "higgsfield":
        # Only the CLI's saved login. Exclude endpoint, API key and session overrides.
        env = {k: v for k, v in os.environ.items() if k.upper() in {
            "HOME", "PATH", "LANG", "LC_ALL", "LC_CTYPE", "TMP", "TEMP", "TMPDIR",
            "SYSTEMROOT", "WINDIR"}}
        env["HIGGSFIELD_DISABLE_TELEMETRY"] = "1"
        return env
    if home is None:
        return {k: v for k, v in os.environ.items() if k.upper() != "CLAUDECODE"
                and not k.upper().endswith(("_API_KEY", "_TOKEN"))
                and not k.upper().startswith("CLAUDE_CODE_")}
    # Never forward default credentials, provider configuration or keyring selectors.
    # A CLI that falls back to HOME must still stay inside this profile.
    env = {k: v for k, v in os.environ.items() if k.upper() in {
        "PATH", "LANG", "LC_ALL", "LC_CTYPE", "TERM", "TMP", "TEMP", "TMPDIR",
        "DISPLAY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "SYSTEMROOT", "WINDIR"}}
    home = Path(home)
    env.update(HOME=str(home), XDG_CONFIG_HOME=str(home / ".config"),
               XDG_CACHE_HOME=str(home / ".cache"), XDG_DATA_HOME=str(home / ".local/share"),
               XDG_STATE_HOME=str(home / ".local/state"))
    if provider == "antigravity":
        env.update(AGY_CLI_FORCE_FILE_TOKEN_STORAGE="1", AGY_ACP_FORCE_FILE_STORAGE="1")
    else:
        env[PROFILE_VARS[provider]] = str(home)
    return env


def grok_signed_in(home):
    """Only check for the profile's own ordinary file, never read credentials."""
    try:
        return stat.S_ISREG((Path(home) / "auth.json").lstat().st_mode)
    except FileNotFoundError:
        return False


def agy_supports_profiles(cli, cwd, env):
    """Reject older or unknown versions that may use the shared system keyring."""
    result = subprocess.run([cli, "--version"], cwd=cwd, env=env, timeout=10,
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                            stderr=subprocess.DEVNULL)
    version = re.fullmatch(rb"(\d+)\.(\d+)\.(\d+)", result.stdout.strip())
    return (result.returncode == 0 and version is not None
            and tuple(map(int, version.groups())) >= (1, 5, 16))


def _run(provider, command, cwd, home=None):
    interactive = provider in ("codex", "grok")
    env = environment(home, provider)
    if home is not None and provider == "antigravity":
        if not agy_supports_profiles(command[0], cwd, env):
            return {"error": "failed"}
    errors = subprocess.PIPE if provider == "higgsfield" else subprocess.DEVNULL
    proc = subprocess.Popen(command, cwd=cwd, env=env, start_new_session=os.name != "nt",
                            stdin=subprocess.PIPE if interactive else subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=errors)
    replies = queue.Queue()

    def read():
        try:
            if provider == "higgsfield":
                replies.put(_workspace_report(proc))
            else:
                replies.put((_rpc if interactive else _usage)(provider, proc))
        except Exception:
            replies.put({"error": "failed"})
        finally:
            proc.stdout.close()
            if proc.stdin:
                proc.stdin.close()

    # Bound blocked pipe reads on Windows as well as POSIX. Never leak CLI stderr.
    try:
        threading.Thread(target=read, daemon=True).start()
        return replies.get(timeout=TIMEOUT)
    except queue.Empty:
        return {"error": "timeout"}
    finally:
        _stop(proc)


def _workspace(provider):
    if provider != "claude":
        return tempfile.TemporaryDirectory(prefix="roomleft-")
    # Claude creates a project record per working path even with session persistence off.
    work = Path.home().resolve() / ".local/state/room-left/claude-work"
    if work.resolve() != work:
        raise OSError("Refusing a redirected Claude workspace")
    work.mkdir(mode=0o700, parents=True, exist_ok=True)
    info = work.lstat()
    if not stat.S_ISDIR(info.st_mode) or (os.name == "posix" and (
            info.st_uid != os.geteuid() or info.st_mode & 0o077)):
        raise OSError("Expected a private Claude workspace")
    return nullcontext(work)


def _executable(name):
    if name != "higgsfield":
        return shutil.which(name)
    # Older units can omit ~/.local/bin. Prefer the official npm package's
    # native binary to its Node launcher. Never search PATH for the generic hf.
    vendor = "node_modules/@higgsfield/cli/vendor/hf"
    for directory in [*map(Path, os.get_exec_path()), Path.home() / ".local/bin"]:
        if not directory.is_absolute():
            continue
        candidates = [directory / vendor, directory / name]
        if directory.name == "bin":
            candidates.insert(0, directory.parent / "lib" / vendor)
        for candidate in candidates:
            if candidate.is_file() and os.access(candidate, os.X_OK):
                return str(candidate)
    return None


def collect(provider, *, home=None):
    """Return a sanitized CLI envelope, or a small stable error object."""
    try:
        if home is not None:
            if provider == "higgsfield" or not os.path.isabs(home):
                return {"error": "failed"}
            if (not os.path.isdir(home) or os.path.realpath(home) != os.fspath(home)
                    or (provider == "grok" and not grok_signed_in(home))):
                return {"error": "signed_out"}
        name, *args = COMMANDS[provider]
        path = _executable(name)
        if not path:
            return {"error": "missing"}
        with _workspace(provider) as work:
            result = _run(provider, [os.path.abspath(path), *args], work, home)
        if len(json.dumps(result, allow_nan=False)) <= MAX_OUTPUT:
            return result
    except Exception:
        pass
    return {"error": "failed"}


if __name__ == "__main__":
    print(json.dumps(collect(sys.argv[1]) if len(sys.argv) == 2 else {"error": "failed"}))
