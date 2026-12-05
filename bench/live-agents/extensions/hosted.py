#!/usr/bin/env python3
"""Opt-in hosted smoke: built-in OpenCode free model, no credentials, tools or user project.

python3 bench/live-agents/extensions/hosted.py --host mac_studio --semguard /absolute/candidate
A provider/model which no longer admits guest requests is BLOCKED, never silently skipped.
"""

import argparse
import json
import shutil
import tempfile
from pathlib import Path

from fixture import calls, checker, project, verify_project
from hosts import events_from, execute, persisted_idle, profile, result
from provider import OK
from run import PACKAGES, plugin_digest

MODEL = "opencode/big-pickle"
PROMPT = "Reply with exactly this text and nothing else: " + OK


def turn(agent, package, binary, enabled):
    cli = shutil.which(agent)
    if cli is None:
        return dict(status="blocked", reason="CLI not installed")
    with tempfile.TemporaryDirectory(prefix="semguard-hosted-", dir="/tmp") as t:
        base = Path(t).resolve()
        env = profile(base, cli)  # allowlist only; no auth environment inherited
        repo = project(base, "unchanged", env)
        checker(base, binary, "unchanged", env)
        if agent == "pi":
            cmd = [cli, "--offline", "--no-extensions", *(["-e", str(package)] if enabled else []), "--no-tools",
                   "--no-session", "--no-context-files", "--no-skills", "--no-mcp", "--no-prompt-templates",
                   "--system-prompt", "Answer the user briefly.", "--model", MODEL, "--mode", "json", "-p", PROMPT]
        else:
            config = dict(plugins=[str(package)] if enabled else [], model=MODEL, enabled_providers=["opencode"],
                          share="disabled", permission={"*": "deny"}, tools={"*": False})
            (Path(env["XDG_CONFIG_HOME"]) / "opencode/opencode.json").write_text(json.dumps(config))
            cmd = [cli, "run", "--standalone", "--format", "json", "--title", "Synthetic smoke", "--model", MODEL, PROMPT]
        rc, expired, ms, out, err = execute(cmd, repo, env, 25)
        events = events_from(out)
        host = result(agent, events)
        if agent == "opencode" and not expired:
            host["persistedIdle"] = persisted_idle(cli, repo, env, events)
        phases, _, survivors = calls(base, agent)
        used_tool = any(e["type"] in ("tool_execution_start", "tool_use") for e in events)
        done = rc == 0 and host.get("persistedIdle", host["terminalEvent"]) and host["replies"] == [OK]
        status = "pass" if done and phases == (["check", "check"] if agent == "pi" else ["UserPromptSubmit", "Stop"]) * enabled else "fail"
        reason = None
        if not done:
            # Only classify known failure text; never emit raw requests, headers or model/system text.
            lower = (out + err).lower()
            errors = [e.get("error", {}) for e in events if e["type"] == "error"]
            codes = [e.get("status") for e in errors if isinstance(e, dict)]
            if 403 in codes and b"network policy" in lower:
                reason = "provider denied by network policy (403)"
            elif 429 in codes:
                reason = "provider free-usage limit (429)"
            elif b"api key" in lower or 401 in codes:
                reason = "requires key"
            else:
                reason = "timeout" if expired else "no successful guest-model reply"
            status = "blocked"
        elif enabled and not phases:
            reason = "no proof plugin ran on this host"
            status = "blocked"
        if used_tool or survivors or not verify_project("unchanged", enabled, repo, env):
            status = "fail"
            reason = "tool use, changed fixture or leftover child"
        return dict(status=status, reason=reason, elapsedMs=ms, checker=phases, usedTool=used_tool, **host)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--host", required=True)
    p.add_argument("--semguard", type=Path, required=True)
    p.add_argument("--packages", type=Path, default=PACKAGES)
    p.add_argument("--agent", choices=["pi", "opencode"], action="append")
    args = p.parse_args()
    binary = args.semguard.resolve(strict=True)
    bad = False
    for agent in args.agent or ["pi", "opencode"]:
        package = args.packages.resolve() / (agent + "-semguard")
        for enabled in [False, True]:
            row = dict(schemaVersion=1, host=args.host, agent=agent, enabled=enabled, provider="hosted", model=MODEL,
                       pluginSHA256=plugin_digest(package))
            row.update(turn(agent, package, binary, enabled))
            print(json.dumps(row), flush=True)
            bad |= row["status"] != "pass"
    return int(bad)


if __name__ == "__main__":
    raise SystemExit(main())
