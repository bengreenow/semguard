#!/usr/bin/env python3
"""Does installing the plugin make the same real CLI turn worse? Runs disabled/enabled pairs.

python3 bench/live-agents/extensions/run.py --semguard /absolute/candidate --host mac_studio --output rows.jsonl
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
from datetime import datetime, timezone
from pathlib import Path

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


def run_turn(agent, cli, package, case, candidate, enabled, timeout):
    script = Script(case, agent)
    # Not under ~: OpenCode discovers instructions/skills while walking cwd's ancestors.
    with tempfile.TemporaryDirectory(prefix="semguard-live-", dir="/tmp") as tmp, endpoint(script) as url:
        base = Path(tmp).resolve()
        env = profile(base, cli)
        repo = project(base, case, env)
        checker(base, candidate, case, env)
        script.file = str(repo / "src/lib.rs")
        cmd = command(agent, cli, env, package if enabled else None, url, script)
        rc, expired, ms, out, err = execute(cmd, repo, env, timeout)
        events = events_from(out)
        observed = result(agent, events)
        if agent == "opencode" and not expired:
            observed["persistedIdle"] = persisted_idle(cli, repo, env, events)
        phases, sessions, survivors = calls(base, agent)
        observed.update(exit=rc, expired=expired, elapsedMs=ms, requests=script.requests, checker=phases,
                        sameSession=sessions == 1, hungChildren=survivors, projectOK=verify_project(case, enabled, repo, env),
                        providerErrors=script.errors, pluginLoadLogged=b"loading plugin" in err and b"/opencode-semguard" in err)
    return observed


def evaluate(row):
    agent, case, enabled = row["agent"], row["case"], row["enabled"]
    delivered = enabled and case in ("finding", "repair")
    nwrites = int(case in ("clean-edit", "finding", "repair")) + int(delivered and case == "repair")
    nchecks = (0 if not enabled or case == "unconfigured" else
               1 if case in ("missing", "hung-start") else 3 if delivered else 2)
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
    if agent == "opencode" and nchecks:
        tests["hook moments"] = row["checker"] == ["UserPromptSubmit"] + ["Stop"] * (nchecks - 1) and row["sameSession"]
    return [name for name, ok in tests.items() if not ok]


def run(args, emit):
    candidate = args.semguard.resolve(strict=True)
    with candidate.open("rb") as f:
        h = hashlib.sha256()
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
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
        for case in args.case or CASES:
            baseline = None
            for enabled in (False, True):
                row = dict(schemaVersion=1, at=datetime.now(timezone.utc).isoformat(), host=args.host, agent=agent,
                           version=version, binarySHA256=h.hexdigest(), pluginSHA256=plugin_digest(package),
                           provider="fixture/loopback", case=case, enabled=enabled, overheadBudgetMs=OVERHEAD_MS)
                try:
                    if not cli:
                        raise FileNotFoundError(agent)
                    row.update(run_turn(agent, cli, package, case, candidate, enabled, args.timeout))
                    if not enabled:
                        baseline = row["elapsedMs"]
                    elif baseline is not None:
                        row["overheadMs"] = row["elapsedMs"] - baseline
                    row["failures"] = evaluate(row)
                    row["status"] = "fail" if row["failures"] else "pass"
                    if not supported and enabled and not row["checker"] and row.get("persistedIdle"):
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
    p.add_argument("--case", choices=CASES, action="append")
    p.add_argument("--agent", choices=("pi", "opencode"), action="append")
    p.add_argument("--timeout", type=int, default=10, choices=range(3, 61), metavar="3..60")
    p.add_argument("--output", type=Path, help="new JSONL results file (never overwritten)")
    args = p.parse_args()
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
