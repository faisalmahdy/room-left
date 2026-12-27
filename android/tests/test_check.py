"""Exercise real subprocess pipes with synthetic CLI replies only."""

import json
import os
import sys
import tempfile
import time
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "server"))
import check


class Checks(unittest.TestCase):
    def probe(self, name, script):
        command = (sys.executable, "-I", "-c", script)
        with tempfile.TemporaryDirectory() as home, \
                patch.object(Path, "home", return_value=Path(home).resolve()), \
                patch.dict(check.COMMANDS, {name: command}, clear=True):
            return check.collect(name)

    def usage(self, name, **overrides):
        report = {
            "session_id": "private",
            "num_turns": 0,
            "usage": {"input_tokens": 0, "output_tokens": 0},
            "result": ("Private project\nClaude Max 5x\nCurrent week (Fable): 19% used · "
                       "day 2 of 7 · resets Dec 15, 1pm (Asia/Bangkok)\nTop tools: Private"),
        }
        report.update(overrides)
        return self.probe(name, "print('Banner'); print(" + repr(json.dumps(report)) +
                          "); print('Update available')")

    def rpc(self, name, response):
        return self.probe(name, r"""
import json, sys, os
assert not os.listdir()
init = json.loads(input())
assert init["id"] == 1 and init["method"] == "initialize"
print('Starting up', flush=True)
print('{"id":9,"result":{"accountId":"private"}}', flush=True)
print('{"id":1,"result":{}}', flush=True)
if "jsonrpc" in init:
    assert init["params"]["_meta"]["clientVersion"] == "0.3.1"
    assert not init["params"]["clientCapabilities"]["terminal"]
    assert json.loads(input()) == {"id":2,"jsonrpc":"2.0","method":"_x.ai/billing","params":{}}
else:
    assert init["params"]["clientInfo"]["version"] == "0.3.1"
    assert json.loads(input()) == {"method":"initialized"}
    assert json.loads(input()) == {"id":2,"method":"account/rateLimits/read"}
print('{"method":"notification","params":{"private":true}}', flush=True)
print(""" + repr(json.dumps({"id": 2, **response})) + ", flush=True)\ninput()")

    def test_codex_limits_model_and_reset_ids(self):
        answer = self.rpc("codex", {"result": {
            "accountId": "private",
            "rateLimits": {"primary": {"usedPercent": 18, "private": 1},
                           "credits": {"hasCredits": True, "balance": "7.4", "id": "private"}},
            "rateLimitsByLimitId": {"other": {"secondary": {"usedPercent": 9}}},
            "rateLimitResetCredits": {"credits": [
                {"id": "private", "status": "available", "expiresAt": 1950000000},
                {"id": "private", "status": "available", "description": "private"},
            ]},
        }})
        self.assertNotIn("private", json.dumps(answer))
        self.assertEqual(answer["id"], 2)
        data = answer["result"]
        self.assertEqual(data["rateLimits"]["credits"]["balance"], "7.4")
        self.assertEqual(data["rateLimitsByLimitId"]["other"]["secondary"]["usedPercent"], 9)
        rows = data["rateLimitResetCredits"]["credits"]
        self.assertEqual(rows[0]["id"], rows[1]["id"])
        self.assertEqual(rows[0]["expiresAt"], 1950000000)

    def test_codex_workspace_controls_only(self):
        data = self.rpc("codex", {"result": {
            "ordinaryUsageAllowed": False,
            "rateLimits": {
                "individualLimit": {"remainingPercent": 33.2, "userId": "private"},
                "spendControlReached": False,
                "rateLimitReachedType": "workspace_member_credits_depleted",
                "organization": "private",
            },
            "rateLimitsByLimitId": {"extra": {
                "individualLimit": {"remainingPercent": "private"},
                "spendControlReached": "private", "rateLimitReachedType": "private"
            }}
        }})["result"]
        self.assertIs(data["ordinaryUsageAllowed"], False)
        self.assertEqual(data["rateLimits"], {
            "individualLimit": {"remainingPercent": 33.2}, "spendControlReached": False,
            "rateLimitReachedType": "workspace_member_credits_depleted"})
        self.assertEqual(data["rateLimitsByLimitId"]["extra"], {"individualLimit": {}})
        self.assertNotIn("private", json.dumps(data))

    def test_grok_extra_usage_redacts_payment_details(self):
        data = self.rpc("grok", {"result": {
            "on_demand_enabled": False,
            "config": {
                "topUpMethod": "TOP_UP_METHOD_SAVED_PAYMENT_METHOD",
                "paymentMethod": {"card": "private"},
                "onDemandUsed": {}, "onDemandCap": {"val": 5000, "account": "private"},
                "additionalUsageLimit": {
                    "state": "STATE_ACTIVE", "spent": {"val": "320", "card": "private"},
                    "resetsAt": "2030-01-02T03:04:05.123Z", "method": "private"
                }
            }
        }})["result"]
        self.assertEqual(data, {"onDemandEnabled": False, "config": {
            "topUpMethod": "TOP_UP_METHOD_SAVED_PAYMENT_METHOD",
            "onDemandUsed": {}, "onDemandCap": {"val": 5000},
            "additionalUsageLimit": {
                "state": "STATE_ACTIVE", "spent": {"val": "320"},
                "resetsAt": "2030-01-02T03:04:05.123Z"
            }
        }})
        for bad in ("private", -1, True, {}, "18446744073709551616"):
            self.assertEqual(check._grok({
                "onDemandEnabled": "private", "config": {
                    "onDemandCap": {"val": bad}, "onDemandUsed": {"id": "private"},
                    "topUpMethod": "private", "prepaidBalance": {"val": bad},
                    "additionalUsageLimit": {"spent": {"val": bad}, "state": "STATE_PRIVATE",
                                             "resetsAt": "private"}
                }
            }), {"config": {}})

    def test_grok_period_and_confirmed_zero(self):
        config = {"currentPeriod": {"end": "2030-01-01T01:02:03+00:00"}, "prepaidBalance": {}}
        reply = self.rpc("grok", {"result": {
            "config": {**config, "paymentMethod": "private"}, "email": "private",
        }})
        self.assertEqual(reply, {"id": 2, "result": {"config": config}})
        bad = self.rpc("grok", {"result": {"config": {"prepaidBalance": {"unexpected": 25}}}})
        self.assertNotIn("prepaidBalance", bad["result"]["config"])

    def test_grok_tier_and_legacy_billing_fallback(self):
        modern = self.rpc("grok", {"result": {"config": {}, "subscription_tier": "Example"}})
        self.assertEqual(modern, {"id": 2, "result": {"config": {}, "subscriptionTier": "Example"}})
        legacy = self.probe("grok", r"""
import json
assert json.loads(input())["method"] == "initialize"
print('{"id":1,"result":{}}', flush=True)
assert json.loads(input())["method"] == "_x.ai/billing"
print('{"id":2,"error":{"code":-32601}}', flush=True)
assert json.loads(input()) == {"id":3,"jsonrpc":"2.0","method":"x.ai/billing","params":{}}
print('{"id":3,"result":{"config":{},"subscriptionTier":"Example"}}', flush=True)
""")
        self.assertEqual(legacy, modern)
        self.assertEqual(self.rpc("grok", {"error": {"code": 401, "message": "Log in"}}),
                         {"error": "signed_out"})

    def test_claude_limit_and_plan_only(self):
        answer = self.usage("claude")
        self.assertEqual(answer["result"], "Current week (Fable): 19% used · resets Dec 15, "
                                           "1pm (Asia/Bangkok)\nClaude Max 5x")
        self.assertNotIn("private", json.dumps(answer).lower())
        self.assertEqual(answer["num_turns"], 0)

    def test_claude_known_billing_sources_without_account_text(self):
        quota = "Current week: 7% used"
        for source in ("your subscription", "extra usage", "your API credits"):
            line = f"You are currently using {source} to power "
            report = check._claude(quota + "\n" + line + "private")
            self.assertEqual(report["result"], quota + "\n" + line + "your Claude Code usage.")
        self.assertEqual(check._claude(quota + "\nYou are currently using private to power usage"),
                         {"result": quota})

    def test_antigravity_group(self):
        bucket = {"window": "5h", "remaining_fraction": 0.6, "private": "private"}
        group = {"name": "Gemini Models", "buckets": [bucket]}
        command = {"name": "usage", "data": {"groups": [group]}, "private": True}
        reply = self.usage("antigravity", status="SUCCESS", command=command)
        self.assertEqual(reply["command"]["data"]["groups"][0]["buckets"][0],
                         {"window": "5h", "remaining_fraction": 0.6})
        self.assertNotIn("private", json.dumps(reply))

    def test_higgsfield_uses_saved_login_and_returns_only_balance_and_plan(self):
        private = {name: "private" for name in (
            "HIGGSFIELD_API_KEY", "HIGGSFIELD_ENDPOINT", "HIGGSFIELD_DISABLE_TELEMETRY",
            "HIGGSFIELD_WORKSPACE", "HIGGSFIELD_ACCESS_TOKEN", "OPENAI_API_KEY", "CODEX_HOME",
            "ROOMLEFT_OWNER", "HTTP_PROXY", "NODE_OPTIONS", "XDG_CONFIG_HOME",
        )}
        with patch.dict(os.environ, private):
            reply = self.probe("higgsfield", r"""
import os, sys
assert not os.listdir() and not sys.stdin.read()
assert os.environ["HIGGSFIELD_DISABLE_TELEMETRY"] == "1"
assert "private" not in os.environ.values()
print("private warning", file=sys.stderr)
print('[{"id":"private","name":"private","plan_type":"ultra","credits":12.34000015258789,'
      '"is_selected":false,"user_role":"private","email":"private@example.test"}]')
""")
        self.assertEqual(reply, {"credits": 12.34, "plan": "Ultra"})
        self.assertEqual(check._higgsfield([{"is_selected": False, "credits": 0,
                                             "plan_type": "Private"}]), {"credits": 0, "plan": None})

    def test_higgsfield_never_combines_workspaces_or_guesses_a_balance(self):
        first = {"is_selected": False, "credits": 5, "plan_type": "private@example.test"}
        second = {"is_selected": True, "credits": 0.00125, "plan_type": "standby"}
        self.assertEqual(check._higgsfield([first, second]), {"credits": 0.00125, "plan": "Standby"})
        for rows in ([], [first, first], [second, second]):
            self.assertEqual(check._higgsfield(rows), {"error": "choose_workspace"})
        for rows in ({"workspaces": [first]}, None, [None], [{"is_selected": True}],
                     [first, {"is_selected": 1}], [{"credits": 0}]):
            self.assertEqual(check._higgsfield(rows), {"error": "failed"})
        for value in (None, True, -1, "12.50", {}, float("nan"), float("inf"), 1e39):
            self.assertEqual(check._higgsfield([{**second, "credits": value}]), {"error": "failed"})

    def test_higgsfield_errors_redact_cli_text_and_reject_failed_output(self):
        script = 'import sys; print(\'[{"is_selected":true,"credits":8}]\'); '
        for message, code in (("private", "failed"), ("Run higgsfield auth login", "signed_out"),
                              ("Not authenticated as private", "signed_out")):
            reply = self.probe("higgsfield", script + f"sys.exit({message!r})")
            self.assertEqual(reply, {"error": code})
        for command in ("print('private')", "print('x' * 600000)", script + "print('[]')",
                        script + "print('x' * 600000, file=sys.stderr)"):
            self.assertEqual(self.probe("higgsfield", command), {"error": "failed"})

    def test_higgsfield_native_paths_never_use_bare_hf_or_a_relative_path(self):
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(Path, "home", return_value=Path(tmp)), \
                patch.dict(os.environ, {"PATH": os.pathsep.join((".", str(Path(tmp) / "bin")))}):
            root = Path(tmp)
            (root / "bin").mkdir()
            generic = root / "bin/hf"
            generic.touch()
            generic.chmod(0o700)
            self.assertEqual(check.collect("higgsfield"), {"error": "missing"})
            self.assertEqual(check.collect("higgsfield", home=root), {"error": "failed"})
            for path in (root / ".local/bin/higgsfield", root / "lib/node_modules/@higgsfield/cli/vendor/hf"):
                path.parent.mkdir(parents=True)
                path.touch()
                path.chmod(0o700)
                with patch.object(check, "_run", return_value={"credits": 1, "plan": None}) as run:
                    self.assertEqual(check.collect("higgsfield"), {"credits": 1, "plan": None})
                    self.assertEqual(run.call_args.args[1],
                                     [str(path), "workspace", "list", "--json", "--no-color"])

    def test_no_unverified_usage(self):
        for provider in ("claude", "antigravity"):
            self.assertEqual(self.usage(provider, num_turns=1), {"error": "spent"})
            self.assertEqual(self.usage(provider, usage={"total_tokens": 1}), {"error": "spent"})
            self.assertEqual(self.usage(provider, usage={}), {"error": "failed"})
            self.assertEqual(self.usage(provider, num_turns=None), {"error": "failed"})

    def test_failures_disclose_no_cli_text(self):
        self.assertEqual(self.rpc("codex", {"error": {"message": "Log in as private"}}),
                         {"error": "signed_out"})
        self.assertEqual(self.rpc("grok", {"error": {"code": -32602, "message": "private"}}),
                         {"error": "failed"})
        self.assertEqual(self.probe("claude", "print('private')"), {"error": "failed"})
        self.assertEqual(self.probe("codex", "print('x' * 600000)"), {"error": "failed"})
        with patch.object(check, "MAX_OUTPUT", 50):
            self.assertEqual(self.usage("claude"), {"error": "failed"})

    def test_reject_unknown_provider_and_missing_cli(self):
        with patch.object(check.shutil, "which", return_value=None) as which:
            self.assertEqual(check.collect("other"), {"error": "failed"})
            which.assert_not_called()
            self.assertEqual(check.collect("codex"), {"error": "missing"})

    def test_only_fixed_usage_commands(self):
        self.assertEqual(set(check.COMMANDS), {"codex", "claude", "antigravity", "grok", "higgsfield"})
        self.assertEqual(check.COMMANDS["higgsfield"],
                         ("higgsfield", "workspace", "list", "--json", "--no-color"))
        self.assertEqual(check.COMMANDS["grok"], ("grok", "agent", "stdio"))
        self.assertEqual(check.COMMANDS["codex"][-1], "app-server")
        self.assertEqual(check.COMMANDS["antigravity"], ("agy", "-p", "/usage", "--output-format", "json"))
        self.assertEqual(check.COMMANDS["claude"][:6],
                         ("claude", "-p", "/usage", "--no-session-persistence", "--output-format", "json"))
        self.assertIn("--strict-mcp-config", check.COMMANDS["claude"])

    def test_hung_server_terminated(self):
        start = time.monotonic()
        with patch.object(check, "TIMEOUT", 0.3):
            answer = self.probe("codex", "import time; time.sleep(12)")
        self.assertEqual(answer, {"error": "timeout"})
        self.assertLess(time.monotonic() - start, 5)


if __name__ == "__main__":
    unittest.main()
