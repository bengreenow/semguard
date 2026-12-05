#!/usr/bin/env python3
"""Does installing the plugin make the same real CLI turn worse? Runs disabled/enabled pairs.

python3 bench/live-agents/extensions/run.py --semguard /absolute/candidate --host mac_studio --output rows.jsonl
Repeat with --server-mode cold, warm, busy (suspended at prompt), and busy-stop (suspended after prompt).
Use cancel.py for the pi RPC cancel-then-prompt lane and hosted.py only for an authorized public model smoke.
A blocked/failed row is emitted and makes the suite exit nonzero. Each timing is one real turn, not a percentile.
Requires pi and/or opencode on PATH, Python 3, git, and `npm ci` in packages/opencode-semguard.
The Model is synthetic. The installed CLI, plugin, tool calls, checker, git tree and terminal session are not.
Never reads an existing agent profile. Every row starts a new disposable project outside the user's home.
"""

import argparse
import hashlib
import json
import re
import shutil
import subprocess
import tempfile
import time
from datetime import datetime, timezone
from pathlib import Path

from daemon import private_daemon
from fixture import CASES, calls, checker, project, verify_project
from hosts import command, events_from, execute, persisted_idle, profile, result
from provider import ACK, OK, Script, endpoint

PACKAGES = Path(__file__).resolve().parents[3] / "packages"
OVERHEAD_MS = 1500


def plugin_digest(package):
    h = hashlib.sha256()
    for path in [package / "package.json", *sorted((package / "src").glob("*.ts"))]:
        if not path.name.endswith(".test.ts"):
            h.update(path.name.encode() + b"\0" + path.read_bytes())
    return h.hexdigest()


def run_turn(agent, cli, entry, case, candidate, enabled, timeout, mode, supported):
    script = Script("finding" if case == "held-pipe" else case, agent)
    # Not under ~: OpenCode discovers instructions/skills while walking cwd's ancestors.
    with tempfile.TemporaryDirectory(prefix="semguard-live-", dir="/tmp") as tmp, endpoint(script) as url:
        base = Path(tmp).resolve()
        env = profile(base, cli)
        repo = project(base, case, env)
        checker(base, candidate, case, env)
        script.file = str(repo / "src/lib.rs")
        cmd = command(agent, cli, env, entry if enabled else None, url, script)
        with private_daemon(mode, candidate, repo, env, script) as daemon:
            start_ns = time.time_ns()
            rc, expired, ms, out, err = execute(cmd, repo, env, timeout)
            # Inspect before resuming a suspended server: an orphan must not get
            # a late answer and disappear from the evidence after cleanup.
            phases, sessions, survivors = calls(base, agent, candidate)
            call_ms = sorted(round((f.stat().st_mtime_ns - start_ns) / 1e6) for f in base.glob("*.started"))
        events = events_from(out)
        observed = result(agent, events)
        if case == "held-pipe":
            observed["helperLaunched"] = (base / "helper.pid").exists()
        if agent == "opencode" and not expired:
            observed["persistedIdle"] = persisted_idle(cli, repo, env, events)
        observed.update(daemon=daemon, checkerStartMs=call_ms, exit=rc, expired=expired, elapsedMs=ms, requests=script.requests, checker=phases,
                        sameSession=sessions == 1, hungChildren=survivors, projectOK=verify_project(case, enabled and supported, repo, env),
                        providerErrors=script.errors, unsupportedLogged=b"requires OpenCode 2.3" in err, pluginLoadLogged=b"loading plugin" in err and b"/opencode-semguard" in err)
    return observed


def evaluate(row):
    agent, case, enabled = row["agent"], row["case"], row["enabled"] and row["supported"]
    delivered = enabled and case in ("finding", "repair") and row["serverMode"] != "busy-stop"
    nwrites = int(case in ("clean-edit", "finding", "repair", "held-pipe")) + int(delivered and case == "repair")
    nchecks = (0 if not enabled or case == "unconfigured" else
               1 if case in ("missing", "hung-start") or row["serverMode"] == "busy" else 2)
    expect = [OK, ACK if case == "finding" else OK] if delivered else [OK]
    requests = row["requests"]
    tests = {
        "completed host turn": not row["expired"] and row["exit"] == 0 and row.get("persistedIdle", row["terminalEvent"]),
        "final assistant replies": row["replies"] == expect,
        "model request count": len(requests) == 1 + nwrites + int(delivered),
        "finding deliveries to model": sum(r["sawFinding"] for r in requests) == int(delivered),
        "host write tool": row["writes"] == nwrites,
        "working tree": row["projectOK"],
        "checker calls": len(row["checker"]) == nchecks,
        "no hung child": row["hungChildren"] == 0,
        "provider script": not row["providerErrors"],
        "wall time vs disabled": row.get("overheadMs", 0) <= OVERHEAD_MS,
    }
    if case == "held-pipe":
        tests["checker helper was exercised"] = row["helperLaunched"] == enabled
    if row["enabled"] and not row["supported"]:
        tests["old CLI actually loaded and declined the plugin"] = row["pluginLoadLogged"] and row["unsupportedLogged"]
    if row["serverMode"] != "off":
        stats = row["daemon"]
        tests["private daemon stopped"] = stats.get("stopped") is True
        if row["serverMode"] in ("warm", "busy", "busy-stop") or (enabled and case != "unconfigured"):
            tests["matching private server"] = stats.get("watchingFixture") is True
    if agent == "opencode" and nchecks:
        tests["hook moments"] = row["checker"] == ["UserPromptSubmit"] + ["Stop"] * (nchecks - 1) and row["sameSession"]
    return [name for name, ok in tests.items() if not ok]


def binary_digest(candidate):
    h = hashlib.sha256()
    with candidate.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def run(args, emit):
    candidate = args.semguard.resolve(strict=True)
    sha = binary_digest(candidate)
    bad = False
    for agent in args.agent or ("pi", "opencode"):
        cli = shutil.which(agent)
        package = args.packages.resolve() / (agent + "-semguard")
        # Versions require no credentials, and run with an empty profile too.
        version = "not installed"
        if cli:
            with tempfile.TemporaryDirectory(dir="/tmp") as t:
                version = subprocess.check_output([cli, "--version"], cwd=t, env=profile(Path(t), cli), timeout=8).decode().strip()
        release = re.search(r"\d+\.\d+\.\d+", version)
        supported = not (agent == "opencode" and release and tuple(map(int, release.group().split("."))) < (2, 3, 0))
        # 2.0 resolves a configured local *directory*/index.ts, not the package's root exports.
        entry = package if supported else package / "src"
        default_cases = {"off": CASES, "busy-stop": ("finding",)}.get(args.server_mode, ("unchanged",))
        for case in args.case or default_cases:
            baseline = None
            for enabled in (False, True):
                row = dict(schemaVersion=1, at=datetime.now(timezone.utc).isoformat(), host=args.host, agent=agent,
                           version=version, binarySHA256=sha, pluginSHA256=plugin_digest(package),
                           provider="fixture/loopback", supported=supported, serverMode=args.server_mode, case=case, enabled=enabled, overheadBudgetMs=OVERHEAD_MS)
                try:
                    if not cli:
                        raise FileNotFoundError(agent)
                    row.update(run_turn(agent, cli, entry, case, candidate, enabled, args.timeout, args.server_mode, supported))
                    if not enabled:
                        baseline = row["elapsedMs"]
                    elif baseline is not None:
                        row["overheadMs"] = row["elapsedMs"] - baseline
                    row["failures"] = evaluate(row)
                    row["status"] = "fail" if row["failures"] else "pass"
                    if not supported and enabled and not row["failures"]:
                        row["normalTurn"] = "pass"
                        row["status"] = "blocked"
                        row["limitation"] = "this installed OpenCode predates the plugin's 2.3 minimum"
                except (OSError, ValueError, KeyError, subprocess.SubprocessError) as err:
                    row.update(status="blocked", limitation=f"{type(err).__name__}: {err}")
                bad |= row["status"] != "pass"
                emit(row)
    return bad


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--host", required=True, help="host label recorded in each row")
    p.add_argument("--semguard", type=Path, required=True, help="candidate binary; never resolved from PATH")
    p.add_argument("--packages", type=Path, default=PACKAGES, help="directory containing the two candidate packages")
    p.add_argument("--server-mode", choices=["off", "cold", "warm", "busy", "busy-stop"], default="off",
                   help="fault matrix uses off; cold/warm/busy exercise the default daemon and verify cleanup")
    p.add_argument("--case", choices=CASES, action="append")
    p.add_argument("--agent", choices=("pi", "opencode"), action="append")
    p.add_argument("--timeout", type=int, default=10, choices=range(3, 61), metavar="3..60")
    p.add_argument("--output", type=Path, help="new JSONL results file (never overwritten)")
    args = p.parse_args()
    if args.server_mode != "off" and args.case and any(c not in ("unchanged", "clean-edit", "finding", "repair") for c in args.case):
        p.error("use an ordinary configured turn in the daemon lane")
    if args.server_mode == "busy" and args.case and args.case != ["unchanged"]:
        p.error("the suspended-daemon fault uses the unchanged turn")
    if args.server_mode == "busy-stop" and args.case and args.case != ["finding"]:
        p.error("the suspended-at-stop fault uses the finding turn")
    output = args.output.open("x") if args.output else None

    def emit(row):
        line = json.dumps(row, separators=(",", ":"))
        print(line, flush=True)
        if output:
            print(line, file=output, flush=True)

    try:
        return int(run(args, emit))
    finally:
        if output:
            output.close()


if __name__ == "__main__":
    raise SystemExit(main())
