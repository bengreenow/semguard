#!/usr/bin/env python3
"""Compare installed CLI turns with the local semguard package disabled vs enabled.

  python3 -B bench/live-agents/native/run.py --agent claude --semguard /abs/path/to/semguard

Stdout is JSONL. Each pair has the same synthetic repo, prompt and loopback provider, but
fresh profiles. For a partial run select --case. No provider credentials or model required.
"""

import argparse
import fcntl
import hashlib
import json
import os
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from pathlib import Path

import daemon
from provider import AFTER_FINDING, REPLY, RULE, Edit, Provider

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
CLEAN = "def value(x):\n    return x\n"
DENIED = "def value(x):\n    assert x\n    return x\n"
CASES = ("no-opt-in", "clean-edit", "unchanged", "finding", "checker-error", "missing", "hung-start", "hung-stop", *daemon.CASES)
DEADLINE = 12  # seconds for the entire CLI invocation, independent of hook timeouts


def invoke(argv, repo, env, before_cleanup=lambda: None):
    begin = time.monotonic()
    proc = subprocess.Popen(argv, cwd=repo, env=env, start_new_session=True, text=True,
                            stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    try:
        stdout, _ = proc.communicate(timeout=DEADLINE)
    finally:
        try:
            before_cleanup()
        finally:
            # An unresponsive host must not leave a CLI or its subprocess group running.
            try:
                os.killpg(proc.pid, signal.SIGKILL)
            except ProcessLookupError:
                pass
            proc.wait(timeout=2)
    if proc.returncode:
        raise RuntimeError(f"{Path(argv[0]).name} exited {proc.returncode}")
    return stdout, round(1000 * (time.monotonic() - begin))


def environment(base, semguard, case):
    home = base / "home"
    for path in [home, home / ".codex", base / "tmp"]:
        path.mkdir()
    probe = base / "bin with spaces" / "semguard"
    probe.parent.mkdir()
    probe.symlink_to(HERE / "probe.py")
    # Allow-list from scratch; never pass through the caller's tokens, shell startup,
    # Git config, plugin registry or agent history. Disable non-fixture HTTP requests.
    return dict(HOME=str(home), TMPDIR=str(base / "tmp"), SHELL="/bin/sh", LANG="en_US.UTF-8",
                PATH=f"{probe.parent}:/opt/homebrew/bin:/usr/bin:/bin:/usr/sbin:/sbin",
                GIT_CONFIG_NOSYSTEM="1", GIT_CONFIG_GLOBAL="/dev/null",
                CODEX_HOME=str(home / ".codex"), CLAUDE_CONFIG_DIR=str(home / ".claude"),
                SEMGUARD_HOME=str(base / "state"), SEMGUARD_SERVER="off", SEMGUARD_BIN=str(probe),
                TURN_CANDIDATE=str(semguard), TURN_FAULT=case, TURN_TRACE=str(base / "trace"),
                TURN_FAULT_LOCK=str(base / "stalled"),
                DISABLE_AUTOUPDATER="1", CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC="1",
                ANTHROPIC_API_KEY="loopback-only", HTTPS_PROXY="http://127.0.0.1:1",
                HTTP_PROXY="http://127.0.0.1:1", NO_PROXY="127.0.0.1,localhost")


def fixture(repo, case, env):
    repo.mkdir()
    invoke(["git", "init", "-q"], repo, env)
    if case != "no-opt-in":
        (repo / "semguard.toml").write_text(f'[rules]\npacks = ["python"]\ndeny = ["{RULE}"]\n')
    (repo / "base.py").write_text(DENIED if case == "unchanged" else CLEAN)
    invoke(["git", "add", "."], repo, env)
    invoke(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@example.invalid", "commit", "-qm", "fixture"], repo, env)
    if case in ("finding", "no-opt-in", "clean-edit"):
        return Edit(repo / "change.py", CLEAN if case == "clean-edit" else DENIED)
    if case == "checker-error":
        rules = repo / ".semguard" / "rules"
        rules.mkdir(parents=True)
        return Edit(rules / "broken.dl", "this is not a rule(\n")
    return None


def load_plugin(agent, cli, base, repo, env):
    market = base / "market"
    rel = Path("packages") / f"{agent}-semguard"
    shutil.copytree(ROOT / rel, market / rel)
    if agent == "claude":
        return ["--plugin-dir", str(market / rel)]
    manifest = Path(".agents/plugins/marketplace.json")
    (market / manifest).parent.mkdir(parents=True)
    shutil.copy2(ROOT / manifest, market / manifest)
    invoke([cli, "plugin", "marketplace", "add", str(market)], repo, env)
    invoke([cli, "plugin", "add", "semguard@semguard"], repo, env)
    return []


def command(agent, cli, provider, plugin_flags, env):
    if agent == "claude":
        env["ANTHROPIC_BASE_URL"] = provider.url
        return [cli, "-p", "--output-format", "stream-json", "--verbose", "--model", "claude-sonnet-4-6",
                "--setting-sources", "user", "--tools", "Write", "--allowedTools",
                "Write", *plugin_flags, "--", provider.prompt]
    return [cli, "exec", "--json", "--dangerously-bypass-hook-trust", "--sandbox", "workspace-write",
            "-c", 'model_provider="fixture"', "-c", 'model="gpt-5.4"', "-c", 'model_providers.fixture.name="fixture"',
            "-c", f'model_providers.fixture.base_url="{provider.url}/v1"', "-c", 'model_providers.fixture.wire_api="responses"',
            "-c", "model_providers.fixture.request_max_retries=0", "-c", "model_providers.fixture.stream_max_retries=0",
            "--", provider.prompt]


def completed_reply(agent, events):
    if agent == "claude":
        results = [e for e in events if e["type"] == "result"]
        if len(results) == 1 and results[0]["subtype"] == "success" and not results[0]["is_error"]:
            return results[0]["result"]
    else:
        final = [e["item"]["text"] for e in events if e["type"] == "item.completed" and e["item"]["type"] == "agent_message"]
        if final and events[-1]["type"] == "turn.completed":
            return final[-1]
    return None


def saved_reply(agent, env):
    # Only inspect the new session in *our empty disposable profile*. Do not accept
    # a transient assistant item that never became the final message in the journal.
    config = Path(env["CLAUDE_CONFIG_DIR"] if agent == "claude" else env["CODEX_HOME"])
    sessions = sorted((config / ("projects" if agent == "claude" else "sessions")).rglob("*.jsonl"))
    if len(sessions) != 1:
        return None
    last = None
    for line in sessions[0].read_text().splitlines():
        event = json.loads(line)
        if agent == "claude" and event["type"] == "assistant":
            blocks = event["message"]["content"]
        elif agent == "codex" and event["type"] == "response_item" and event["payload"].get("role") == "assistant":
            blocks = event["payload"]["content"]
        else:
            continue
        last = "".join(b["text"] for b in blocks if b["type"] in ("text", "output_text"))
    return last


def baseline_count(state):
    # Inspect only our own throwaway SEMGUARD_HOME while the first request is in flight,
    # before any edit/Stop. Captures actual checker output, not just hook registration.
    records = list(state.glob("hooks/*/*.json"))
    if len(records) == 1:
        turn = json.loads(records[0].read_text())
        # v0.5 stored the same prompt violations under start.violations.
        known = turn.get("violations", turn.get("start", {}).get("violations"))
        if isinstance(known, list):
            return len(known)
    return None


def reaped_fault(base):
    lock = base / "stalled"
    if not lock.exists():
        return None
    with lock.open() as f:
        try:
            fcntl.flock(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            # Only this fixture writes/locks the file. Kill our injected sleeper on failure.
            os.kill(int(f.read()), signal.SIGKILL)
            return False
    return True


def run_turn(base, agent, cli, semguard, case, enabled):
    env = environment(base, semguard, case)
    repo = base / "repo"
    edit = fixture(repo, case, env)
    plugin = load_plugin(agent, cli, base, repo, env) if enabled else []
    state = Path(env["SEMGUARD_HOME"])
    snapshot = {}
    with daemon.lane(case, semguard, repo, env) as server:
        def before_first_reply():
            snapshot["first_request_ms"] = round(1000 * (time.monotonic() - started))
            snapshot["baseline"] = baseline_count(state)
            if case == "daemon-paused":
                server.pause()

        with Provider(edit, before_first_reply) as provider:
            started = time.monotonic()
            stdout, elapsed = invoke(command(agent, cli, provider, plugin, env), repo, env,
                                     lambda: snapshot.update(fault_reaped=reaped_fault(base)))
            events = [json.loads(line) for line in stdout.splitlines()]
            reply = completed_reply(agent, events)
    trace = [json.loads(line) for line in (base / "trace").read_text().splitlines()] if (base / "trace").exists() else []
    hooks = [t["event"] for t in trace if t["command"] == "hook"]
    return dict(ms=elapsed, first_request_ms=snapshot.get("first_request_ms"),
                reply=reply if reply in (REPLY, AFTER_FINDING) else None,
                saved_final=bool(reply and reply == saved_reply(agent, env)),
                daemon_requests=[server.before, server.after] if server else None,
                replies=provider.replies, hooks=hooks, baseline=snapshot.get("baseline"),
                state_written=any(p.is_file() for p in state.rglob("*")),
                edit_ok=(not edit or edit.file.is_file() and edit.file.read_text() == edit.content),
                repo_ok=invoke(["git", "status", "--porcelain=v1", "--untracked-files=all"], repo, env)[0] ==
                        (f"?? {edit.file.relative_to(repo)}\n" if edit else ""), fault_reaped=snapshot["fault_reaped"])


def verify(row, baseline_ms):
    agent, case, enabled = row["agent"], row["case"], row["plugin"] == "on"
    finding = enabled and case == "finding"
    reply = AFTER_FINDING if finding else REPLY
    edited = case in ("finding", "no-opt-in", "clean-edit", "checker-error")
    replies = (["Write" if agent == "claude" else "exec_command"] if edited else []) + [REPLY]
    if finding:
        replies.append(AFTER_FINDING)
    hooks = (["UserPromptSubmit", "Stop"] + (["Stop"] if finding else [])) if enabled else []
    baseline = None if not enabled or case in ("no-opt-in", "missing", "hung-start") else (1 if case == "unchanged" else 0)
    checks = dict(reply=row["reply"] == reply, saved_final=row["saved_final"], requests=row["replies"] == replies, hooks=row["hooks"] == hooks,
                  baseline=row["baseline"] == baseline, files=row["edit_ok"] and row["repo_ok"],
                  fault_reaped=row["fault_reaped"] == (True if enabled and case.startswith("hung-") else None),
                  no_checker_state=(enabled and case != "no-opt-in") or case in ("daemon-warm", "daemon-paused")
                                   or not row["state_written"])
    if case in daemon.CASES:
        before = 0 if case == "daemon-cold" else 1
        served = (1 if case == "daemon-paused" else 2) if enabled else 0
        checks["served_by_private_daemon"] = row["daemon_requests"] == [before, before + served]
    if enabled:
        # Same-host paired control. A stalled executable must not cost a 12s CLI timeout
        # (or the actual 20s hang). Tolerance includes cold CLI and filesystem jitter.
        checks["baseline_completed"] = baseline_ms is not None
        if baseline_ms is not None:
            row["added_ms"] = row["ms"] - baseline_ms
            checks["bounded_delay"] = row["added_ms"] <= (2000 if case.startswith("hung-") or case == "daemon-paused" else 1500)
    return [name for name, passed in checks.items() if not passed]


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--agent", required=True, choices=("claude", "codex"))
    ap.add_argument("--semguard", required=True, type=Path, help="explicit candidate, not the global installation")
    ap.add_argument("--cli", help="installed agent executable (default: PATH or ~/.local/bin)")
    ap.add_argument("--case", choices=CASES, action="append")
    ap.add_argument("--host-label", default="local")
    args = ap.parse_args()
    cli = args.cli or shutil.which(args.agent) or str(Path.home() / ".local/bin" / args.agent)
    binary = args.semguard.resolve(strict=True)
    digest = hashlib.sha256()
    with binary.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            digest.update(chunk)
    sha = digest.hexdigest()
    plugin = ROOT / "packages" / f"{args.agent}-semguard"
    inputs = sorted(p for p in plugin.rglob("*.json") if p.is_file())
    if args.agent == "codex":
        inputs.append(ROOT / ".agents/plugins/marketplace.json")
    plugin_sha = hashlib.sha256(b"\0".join(p.read_bytes() for p in inputs)).hexdigest()
    failures = 0
    version = None
    for case in args.case or CASES:
        baseline_ms = None
        for enabled in (False, True):
            row = dict(schema=1, host=args.host_label, agent=args.agent, provider="loopback-fixture", binary_sha256=sha,
                       plugin_sha256=plugin_sha, started_at=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
                       case=case, plugin="on" if enabled else "off", server="default" if case in daemon.CASES else "off")
            try:
                with tempfile.TemporaryDirectory(prefix="sg-turn-", dir="/tmp") as scratch:
                    base = Path(scratch).resolve()
                    if version is None:
                        version = subprocess.check_output([cli, "--version"], cwd=base, env={"HOME": str(base),
                                                          "PATH": "/usr/bin:/bin"}, text=True, timeout=5).strip()
                    row["version"] = version
                    row.update(run_turn(base, args.agent, cli, binary, case, enabled))
                errors = verify(row, baseline_ms)
                if not enabled and not errors:
                    baseline_ms = row["ms"]
                row["status"] = "fail" if errors else "pass"
                if errors:
                    row["errors"] = errors
            except FileNotFoundError as error:
                row.update(status="blocked", errors=[f"missing {Path(error.filename).name}"])
            except (RuntimeError, subprocess.SubprocessError, ValueError, OSError) as error:
                row.update(status="fail", errors=[type(error).__name__ if isinstance(error, subprocess.TimeoutExpired) else str(error)])
            print(json.dumps(row, separators=(",", ":")), flush=True)
            failures += row["status"] != "pass"
    return bool(failures)


if __name__ == "__main__":
    sys.exit(main())
