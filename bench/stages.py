#!/usr/bin/env python3
"""Where one build's edit turn goes, stage by stage, on each project turns.py names
(RFD0021, RFD0022).

    python3 bench/stages.py --semguard <semguard> --targets <dir> [--turns 7] [--label L]
        [--only name,...]

For each target, on its own copy (an APFS clone) and through a warm server of its own,
it appends a comment to the file turns.py edits, `--turns` times, and checks after each
append: each check summarizes that file again, and finds every other file by its stat.
It prints the median of each stage of the report's `stages_ms`, and what each turn spent
loading (`*.load`): the first turn summarizes the edited file from nothing, and the
others from what the server kept of it (RFD0022). Results, every turn and its
provenance, go to bench/results/<time>-<label>.json.
"""

import argparse
import datetime
import json
import os
import platform
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

import turns

# semguard trusts a file's stat once the file is older than its racy window (2 s), and a
# copy's files are new.
RACY_WINDOW_S = 2.5


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--semguard", required=True)
    parser.add_argument("--targets", required=True)
    parser.add_argument("--turns", type=int, default=7)
    parser.add_argument("--label", default="stages")
    parser.add_argument("--only", default="")
    parser.add_argument("--out", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "results"))
    options = parser.parse_args()
    semguard = os.path.abspath(options.semguard)
    only = set(filter(None, options.only.split(",")))
    home = tempfile.mkdtemp(prefix="semguard-stages-")
    env = dict(os.environ, SEMGUARD_HOME=home, SEMGUARD_SERVER="on")
    started_at = datetime.datetime.now(datetime.timezone.utc)
    results = {
        "label": options.label,
        "started": started_at.isoformat(),
        "host": platform.node(),
        "machine": platform.machine(),
        "load_before": os.getloadavg(),
        "turns": options.turns,
        "build": {
            "path": semguard.replace(os.path.expanduser("~"), "~"),
            "version": subprocess.run([semguard, "--version"], capture_output=True, text=True).stdout.strip(),
        },
        "targets": {},
    }
    stamp = started_at.strftime("%Y-%m-%dT%H-%M-%SZ")
    out = os.path.join(options.out, f"{stamp}-{options.label}.json")
    os.makedirs(options.out, exist_ok=True)

    try:
        for target, edited in turns.TARGETS:
            if only and target not in only:
                continue
            source = os.path.join(options.targets, target)
            root = os.path.join(home, "trees", target)
            os.makedirs(os.path.dirname(root), exist_ok=True)
            subprocess.run(["cp", "-c", "-R", source, root], check=True)
            time.sleep(RACY_WINDOW_S)
            # The first check summarizes every file; the second finds each by its stat.
            for _ in range(2):
                turns.run(semguard, root, ["check", "--format", "json"], env)
            comment = turns.COMMENT[os.path.splitext(edited)[1]]
            checked = []
            for at in range(options.turns):
                with open(os.path.join(root, edited), "a") as file:
                    file.write(f"\n{comment} semguard stages {at}\n")
                wall, report, done = turns.run(semguard, root, ["check", "--format", "json"], env)
                if report is None:
                    raise SystemExit(f"{target}: {done.stderr.decode()[-2000:]}")
                checked.append({
                    "wall_ms": wall,
                    "total_ms": report["timings_ms"]["total"],
                    "stages_ms": report["stages_ms"],
                    "answer": (report.get("server") or {}).get("answer"),
                    "files": report["files"],
                })
            subprocess.run([semguard, "server", "stop"], cwd=root, env=env, capture_output=True)

            stages = {}
            for turn in checked:
                for stage, ms in turn["stages_ms"].items():
                    stages.setdefault(stage, []).append(ms)
            medians = sorted(((statistics.median(ms), stage) for stage, ms in stages.items()), reverse=True)
            total = statistics.median(turn["total_ms"] for turn in checked)
            loads = [sum(ms for stage, ms in turn["stages_ms"].items() if stage.endswith(".load")) for turn in checked]
            print(f"{target}: check {total:.1f} ms; " + ", ".join(f"{stage} {ms:.1f}" for ms, stage in medians[:9]), flush=True)
            print("   load each turn: " + ", ".join(f"{ms:.1f}" for ms in loads), flush=True)
            results["targets"][target] = {
                "rev": turns.git("rev-parse", "HEAD", cwd=source),
                "edit": edited,
                "turns": checked,
            }
    finally:
        results["load_after"] = os.getloadavg()
        shutil.rmtree(home, ignore_errors=True)
        with open(out, "w") as file:
            json.dump(results, file, indent=1)
            file.write("\n")
    print(f"wrote {out}")


if __name__ == "__main__":
    sys.exit(main())
