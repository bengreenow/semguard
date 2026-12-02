#!/usr/bin/env python3
"""Builds of semguard, run in turns on one project: how much memory each build's server
holds after the turns bench/turns.py times (RFD0021).

    python3 bench/memory.py --builds <semguard>,<semguard>... --target <dir> --edit <file>
        [--rounds 5] [--label L]

For each round, each build in turn (base first, then the other way round) gets its own
copy of the target (an APFS clone) and its own SEMGUARD_HOME, and its server is asked for
two warm checks, then 9 edit turns, 9 turns that add a function, and 9 reused answers,
as bench/turns.py asks. Then it records the server's:

- resident memory (`ps -o rss`), what turns.py records;
- physical footprint, now and at its peak (`vmmap --summary`): what macOS charges the
  process for, dirty and compressed memory, and not what it could drop. A server's
  resident memory after the same turns spreads more than its peak footprint does.

Results, every sample and their provenance, go to bench/results/<time>-<label>.json.
"""

import argparse
import datetime
import json
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

import turns

UNITS = {"K": 1 / 1024, "M": 1, "G": 1024}


def footprint_mib(summary, label):
    """The value `vmmap --summary` gives `label`, in MiB."""
    found = re.search(re.escape(label) + r":\s+([0-9.]+)([KMG])", summary)
    return float(found.group(1)) * UNITS[found.group(2)] if found else None


def sample(semguard, source, edited):
    """The memory of `semguard`'s server after a turn's worth of checks on a copy of `source`."""
    # One level under the temporary directory, as turns.py's: a server's socket is in its
    # home, and a socket's path has at most 104 bytes.
    home = tempfile.mkdtemp(prefix="semguard-memory-")
    root = os.path.join(home, "tree")
    env = dict(os.environ, SEMGUARD_HOME=os.path.join(home, "semguard"), SEMGUARD_SERVER="on")
    try:
        subprocess.run(["cp", "-c", "-R", source, root], check=True)
        # Outside the racy window: the server trusts a file's stat only after it.
        time.sleep(2.5)
        check = lambda: turns.run(semguard, root, ["check", "--format", "json"], env)
        comment = turns.COMMENT[os.path.splitext(edited)[1]]
        check()
        check()
        for n in range(1, 10):
            with open(os.path.join(root, edited), "ab") as file:
                file.write(f"\n{comment} turn {n}\n".encode())
            check()
        for n in range(1, 10):
            turns.declare(os.path.join(root, edited), n)
            check()
        for _ in range(9):
            check()
        status = subprocess.run([semguard, "server", "status"], cwd=root, env=env, capture_output=True, text=True).stdout
        pid = status.split("pid ", 1)[1].split(",", 1)[0]
        summary = subprocess.run(["vmmap", "--summary", pid], capture_output=True, text=True).stdout
        taken = {
            "rss_mib": turns.server_rss_kib(semguard, root, env) / 1024,
            "footprint_mib": footprint_mib(summary, "Physical footprint"),
            "peak_footprint_mib": footprint_mib(summary, "Physical footprint (peak)"),
        }
        return taken
    finally:
        subprocess.run([semguard, "server", "stop"], cwd=home, env=env, capture_output=True)
        shutil.rmtree(home, ignore_errors=True)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--builds", required=True, help="comma-separated semguard binaries")
    parser.add_argument("--target", required=True)
    parser.add_argument("--edit", required=True, help="the file a turn edits, relative to --target")
    parser.add_argument("--rounds", type=int, default=5)
    parser.add_argument("--label", default="memory")
    parser.add_argument("--out", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "results"))
    options = parser.parse_args()
    builds = [os.path.abspath(path) for path in options.builds.split(",")]
    started = datetime.datetime.now(datetime.timezone.utc)
    home = os.path.expanduser("~")
    results = {
        "label": options.label,
        "started": started.isoformat(),
        "host": platform.node(),
        "machine": platform.machine(),
        "load_before": os.getloadavg(),
        "rounds": options.rounds,
        "target": {"name": os.path.basename(options.target.rstrip("/")), "rev": turns.git("rev-parse", "HEAD", cwd=options.target), "edit": options.edit},
        "builds": [{"path": path.replace(home, "~"), "version": subprocess.run([path, "--version"], capture_output=True, text=True).stdout.strip()} for path in builds],
        "samples": {path.replace(home, "~"): [] for path in builds},
    }
    for at in range(options.rounds):
        for path in builds if at % 2 == 0 else list(reversed(builds)):
            taken = sample(path, options.target, options.edit)
            results["samples"][path.replace(home, "~")].append(taken)
            print(f"round {at + 1} {path.replace(home, '~')}: {taken}", flush=True)
    results["load_after"] = os.getloadavg()
    os.makedirs(options.out, exist_ok=True)
    out = os.path.join(options.out, f"{started.strftime('%Y-%m-%dT%H-%M-%SZ')}-{options.label}.json")
    with open(out, "w") as file:
        json.dump(results, file, indent=1)
    for path, taken in results["samples"].items():
        columns = {key: [t[key] for t in taken] for key in taken[0]}
        print(f"{path}: " + ", ".join(f"{key} median {statistics.median(v):.1f} [{min(v):.1f}-{max(v):.1f}]" for key, v in columns.items()))
    print(f"wrote {out}")


if __name__ == "__main__":
    sys.exit(main())
