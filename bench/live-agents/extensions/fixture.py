"""A tiny git project + a pass-through tap on SEMGUARD_BIN (only fault rows substitute failures)."""

import json
import os
import signal
import subprocess
from pathlib import Path

from provider import CLEAN, DIRTY, ORIGINAL, RULE


CASES = ("unconfigured", "unchanged", "clean-edit", "finding", "repair", "missing", "lost-at-stop", "hung-start", "hung-stop", "held-pipe")


def git(repo, env, *args):
    return subprocess.check_output(["git", "-c", "user.name=Fixture", "-c", "user.email=fixture@invalid.example",
                                    "-c", "core.hooksPath=/dev/null", *args], cwd=repo, env=env, timeout=5).decode().strip()


def project(base, case, env):
    repo = base / "repo"
    (repo / "src").mkdir(parents=True)
    (repo / "Cargo.toml").write_text('[package]\nname = "fixture"\n')
    (repo / "src/lib.rs").write_text(DIRTY if case == "unchanged" else ORIGINAL)
    if case != "unconfigured":
        (repo / "semguard.toml").write_text("")
        rules = repo / ".semguard/rules"
        rules.mkdir(parents=True)
        (rules / f"{RULE}.dl").write_text('% Fixture values must not read the environment.\nref(From, To, _, File, Line), startsWith(To, "std::env::var")\n')
    git(repo, env, "init", "-q")
    git(repo, env, "add", ".")
    git(repo, env, "commit", "-qm", "fixture")
    return repo


def verify_project(case, enabled, repo, env):
    content = {"unchanged": DIRTY, "clean-edit": CLEAN, "finding": DIRTY, "held-pipe": DIRTY,
               "repair": CLEAN if enabled else DIRTY}.get(case, ORIGINAL)
    changed = case in ("finding", "clean-edit", "repair", "held-pipe")
    return ((repo / "src/lib.rs").read_text() == content and
            git(repo, env, "status", "--porcelain") == ("M src/lib.rs" if changed else ""))


def checker(base, candidate, case, env):
    # Keep the launcher at a stable path; otherwise each Mac must inspect a brand-new executable per row.
    tap = Path(__file__).with_name("trace-checker.sh").resolve()
    (base / "hang.py").write_text("import signal, time\nsignal.signal(signal.SIGTERM, signal.SIG_IGN)\ntime.sleep(30)\n")
    env.update(SEMGUARD_BIN=str(tap), TAP=str(base), CANDIDATE=str(candidate), FAULT=case)


def calls(base, agent, candidate=None):
    path = base / "calls"
    phases, sessions, survivors = [], set(), 0
    pids = path.read_text().splitlines() if path.exists() else []
    for pid in pids:
        if agent == "opencode":
            event = json.loads((base / f"{pid}.json").read_text())
            phases.append(event["hook_event_name"])
            sessions.add(event["session_id"])
        else:
            phases.append("check")
    helper = base / "helper.pid"
    if helper.is_file():
        pids.append(helper.read_text().strip())
    for pid in pids:
        # A stuck child may be in a private server's process group. Match its
        # recorded PID + unique cwd before killing a native checker; never kill by name.
        ps = subprocess.run(["ps", "-p", pid, "-o", "command="], capture_output=True, text=True, timeout=3)
        own = str(base / "hang.py") in ps.stdout
        if candidate is not None and str(candidate) in ps.stdout:
            cwd = subprocess.run(["/usr/sbin/lsof", "-a", "-p", pid, "-d", "cwd", "-Fn"],
                                 capture_output=True, text=True, timeout=4)
            own = f"n{base / 'repo'}" in cwd.stdout.splitlines()
        if own:
            survivors += 1
            try:
                os.kill(int(pid), signal.SIGKILL)
            except ProcessLookupError:
                pass
    return phases, len(sessions), survivors
