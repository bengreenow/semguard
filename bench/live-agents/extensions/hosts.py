"""Disposable profiles + evidence from the installed hosts' JSON event streams."""

import json
import os
import signal
import subprocess
import time
from pathlib import Path

from provider import ACK, OK


def profile(base, cli):
    home = base / "home"
    for directory in (home, home / "pi", home / "config/opencode", base / "tmp"):
        directory.mkdir(parents=True, exist_ok=True)
    # Don't inherit API keys, auth/profile paths, plugins, custom shells or git config.
    return dict(HOME=str(home), PATH=f"{Path(cli).parent}:/opt/homebrew/bin:/usr/bin:/bin", SHELL="/bin/sh",
                TMPDIR=str(base / "tmp"), XDG_CONFIG_HOME=str(home / "config"), XDG_STATE_HOME=str(home / "state"),
                XDG_CACHE_HOME=str(home / "cache"), XDG_DATA_HOME=str(home / "data"), GIT_CONFIG_NOSYSTEM="1",
                PI_CODING_AGENT_DIR=str(home / "pi"), PI_OFFLINE="1", PI_TELEMETRY="0",
                OPENCODE_DISABLE_MODELS_FETCH="1", OPENCODE_DISABLE_AUTOUPDATE="1", OPENCODE_DISABLE_CLAUDE_CODE="1",
                OPENCODE_DISABLE_EXTERNAL_SKILLS="1", OPENCODE_DISABLE_DEFAULT_PLUGINS="1",
                SEMGUARD_HOME=str(base / "semguard-home"), SEMGUARD_SERVER="off")


def command(agent, cli, env, plugin, url, script):
    if agent == "pi":
        config = Path(env["PI_CODING_AGENT_DIR"]) / "models.json"
        provider = dict(baseUrl=url, api="openai-completions", apiKey=script.key, models=[dict(id="fixture")])
        config.write_text(json.dumps({"providers": {"fixture": provider}}))
        return [cli, "--no-extensions", *(["-e", str(plugin)] if plugin else []), "--no-mcp", "--no-skills",
                "--no-context-files", "--no-prompt-templates", "--no-themes", "--offline", "--no-session",
                "--tools", "write", "--model", "fixture/fixture", "--mode", "json", "-p", script.prompt()]
    config = Path(env["XDG_CONFIG_HOME"]) / "opencode/opencode.json"
    provider = dict(npm="@ai-sdk/openai-compatible", name="Fixture", options=dict(baseURL=url, apiKey=script.key),
                    models={"fixture": {"name": "Fixture"}})
    config.write_text(json.dumps(dict(provider={"fixture": provider}, model="fixture/fixture", share="disabled",
                                      plugins=[str(plugin)] if plugin else [], enabled_providers=["fixture"])))
    return [cli, "run", "--standalone", "--format", "json", "--print-logs", "--title", "Fixture", "--auto",
            "--model", "fixture/fixture", script.prompt()]


def execute(cmd, repo, env, timeout):
    start = time.monotonic()
    proc = subprocess.Popen(cmd, cwd=repo, env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                            stdin=subprocess.DEVNULL, start_new_session=True)
    expired = False
    try:
        out, err = proc.communicate(timeout=timeout)
    except subprocess.TimeoutExpired:
        expired = True
        os.killpg(proc.pid, signal.SIGKILL)
        out, err = proc.communicate(timeout=3)
    elapsed = round(1000 * (time.monotonic() - start))
    return proc.returncode, expired, elapsed, out, err


def events_from(out):
    events = []
    for line in out.splitlines():
        if line.startswith(b"{"):
            events.append(json.loads(line))
    return events


def persisted_idle(cli, repo, env, events):
    # `run --format json` can close its stream before the final step_finish.
    # Export exactly THIS disposable session; a text chunk or exit 0 isn't idle.
    session = next((e["sessionID"] for e in events if "sessionID" in e), None)
    if not session:
        return False
    rc, _, _, out, _ = execute([cli, "session", "export", "--standalone", session], repo, env, 6)
    if rc != 0:
        return False
    saved = json.loads(out)
    last = saved["messages"][-1]
    return saved["info"]["id"] == session and last["type"] == "idle" and last["outcome"] == "succeeded"


def result(agent, events):
    if agent == "pi":
        messages = [e["message"] for e in events if e["type"] == "message_end" and e["message"]["role"] == "assistant"]
        replies = [part["text"] for m in messages for part in m["content"] if part["type"] == "text"]
        settled = any(e["type"] == "agent_settled" and e["aborted"] is False for e in events)
        writes = sum(e["type"] == "tool_execution_end" and e["toolName"] == "write" and not e["isError"] for e in events)
        complete = bool(messages and messages[-1]["stopReason"] == "stop" and settled)
    else:
        replies = [e["part"]["text"] for e in events if e["type"] == "text"]
        complete = any(e["type"] == "step_finish" and e["part"]["reason"] == "stop" for e in events)
        writes = sum(e["type"] == "tool_use" and e["part"]["tool"] == "write" and
                     e["part"]["state"]["status"] == "completed" for e in events)
    # Don't serialize provider/host text. Only fixture-owned response markers count.
    return dict(terminalEvent=complete, replies=[s if s in (OK, ACK) else "unexpected" for s in replies], writes=writes)
