"""Read one signed-in CLI's quotas. No sign-in files, prompts, or user-supplied commands."""

import json
import os
import queue
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading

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
}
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
    for key in ("primary", "secondary"):
        if src.get(key):
            out[key] = _fields(src[key], "usedPercent", "windowDurationMins", "resetsAt")
    if src.get("credits"):
        out["credits"] = _fields(src["credits"], "hasCredits", "unlimited", "balance")
    return out


def _codex(result):
    data = _fields(result, "ordinaryUsageAllowed")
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


def _grok(result):
    src = result["config"]
    config = _fields(src, "billingPeriodStart", "billingPeriodEnd", "creditUsagePercent")
    if src.get("currentPeriod"):
        config["currentPeriod"] = _fields(src["currentPeriod"], "type", "start", "end")
    balance = src.get("prepaidBalance")
    # An empty Cent object means zero. Never turn an invalid object into an empty one.
    if balance == {} or isinstance(balance, dict) and _fields(balance, "val"):
        config["prepaidBalance"] = _fields(balance, "val")
    return {**_fields(result, "subscriptionTier"), "config": config}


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
        params = {"clientInfo": {"name": "roomleft", "title": "Room Left", "version": "0.1.0"}}
    else:
        params = {
            "protocolVersion": 1,
            "clientCapabilities": {"fs": {"readTextFile": False, "writeTextFile": False},
                                   "terminal": False},
            "_meta": {"clientType": "roomleft", "clientVersion": "0.1.0",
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
        send("x.ai/billing", id=2, params={})
    answer = reply(2)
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
    return {"result": "\n".join(rows)}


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


def _run(provider, command, cwd):
    interactive = provider in ("codex", "grok")
    env = {k: v for k, v in os.environ.items() if k.upper() not in {
        "CLAUDECODE", "ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "OPENAI_API_KEY",
        "XAI_API_KEY", "GEMINI_API_KEY"} and not k.upper().startswith("CLAUDE_CODE_")}
    proc = subprocess.Popen(command, cwd=cwd, env=env, start_new_session=os.name != "nt",
                            stdin=subprocess.PIPE if interactive else subprocess.DEVNULL,
                            stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    replies = queue.Queue()

    def read():
        try:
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


def collect(provider):
    """Return a sanitized CLI envelope, or a small stable error object."""
    try:
        name, *args = COMMANDS[provider]
        path = shutil.which(name)
        if not path:
            return {"error": "missing"}
        with tempfile.TemporaryDirectory(prefix="roomleft-") as work:
            result = _run(provider, [os.path.abspath(path), *args], work)
        if len(json.dumps(result, allow_nan=False)) <= MAX_OUTPUT:
            return result
    except Exception:
        pass
    return {"error": "failed"}


if __name__ == "__main__":
    print(json.dumps(collect(sys.argv[1]) if len(sys.argv) == 2 else {"error": "failed"}))
