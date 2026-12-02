#!/usr/bin/env python3
"""Two builds of semguard, run in turns on the same projects: what an agent's turn costs
with each, and whether they find the same violations (RFD0019).

    python3 bench/turns.py --base <semguard> --new <semguard> --targets <dir> [--runs 9]
        [--label L] [--only name,...]

Each target is a directory under --targets with an semguard.toml, and the file a turn
edits (TARGETS below). For each target it records:

- violations: whether both builds find the same ones, checked cold in their own process;
- cold: `check --no-cache` in its own process, every file parsed;
- edit: through each build's own warm server (its own SEMGUARD_HOME), asked at once after
  one line is appended to the target's file: the request checks;
- declare: the same, after a new function is added to the target's file, as an agent's
  turn adds one, and as bench/defects.ts plants its defects (RFD0021);
- reused: through the warm server, nothing changed: a reused report;
- the resident memory of each build's server, once it's done.

Each build reads its own copy of the target (an APFS clone), so one build's server never
sees, and starts checking, the other's edit.

Every point runs the two builds alternately, base then new then new then base, so drift
in the machine's load lands on both. Each sample is the wall time of the `semguard check
--format json` process, as pi-semguard runs it, and the report's own `timings_ms.total`.
Results, every sample and their provenance, go to bench/results/<time>-<label>.json.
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

# A target's name, and the file a turn edits in it.
TARGETS = [
    ("Alamofire", "Source/Core/Session.swift"),
    ("Polly", "src/Polly.Core/ResiliencePipelineBuilderBase.cs"),
    ("ripgrep", "crates/core/flags/defs.rs"),
    ("zod", "packages/zod/src/v4/core/schemas.ts"),
    ("fzf", "src/terminal.go"),
    ("gson", "gson/src/main/java/com/google/gson/Gson.java"),
    ("httpx", "httpx/_client.py"),
    ("django", "django/utils/text.py"),
]

# A comment in each language, appended by an edit.
COMMENT = {".swift": "//", ".cs": "//", ".rs": "//", ".ts": "//", ".go": "//", ".java": "//", ".py": "#"}

# A new function in each language, the nth a turn declares: and whether it goes in the
# file's last type, as a Java method does, or at its end.
DECLARATION = {
    ".swift": ("func semguardTurn{n}() -> Int {{ {n} }}", False),
    ".cs": ("public static class SemguardTurn{n} {{ public static int Run() => {n}; }}", False),
    ".rs": ("pub fn semguard_turn_{n}() -> u32 {{ {n} }}", False),
    ".ts": ("export function semguardTurn{n}(): number {{ return {n}; }}", False),
    ".go": ("func semguardTurn{n}() int {{ return {n} }}", False),
    ".java": ("  static int semguardTurn{n}() {{ return {n}; }}", True),
    ".py": ("def semguard_turn_{n}():\n    return {n}", False),
}


def declare(path, n):
    """Adds the nth function a turn declares to the file at `path`."""
    text, inside = DECLARATION[os.path.splitext(path)[1]]
    with open(path) as file:
        old = file.read()
    code = text.format(n=n)
    if inside:
        end = old.rindex("}")
        new = f"{old[:end]}{code}\n{old[end:]}"
    else:
        new = f"{old}\n\n{code}\n"
    with open(path, "w") as file:
        file.write(new)


def run(semguard, root, args, env):
    started = time.perf_counter()
    done = subprocess.run([semguard, *args], cwd=root, env=env, capture_output=True)
    wall = (time.perf_counter() - started) * 1e3
    report = json.loads(done.stdout) if done.stdout.startswith(b"{") else None
    return wall, report, done


def violations(report):
    return sorted(
        json.dumps([v["rule"], v["file"], v["line"], v["severity"], v["status"], v["bindings"]], sort_keys=True)
        for v in report["violations"]
    )


def server_rss_kib(semguard, root, env):
    """The resident memory of the build's server, from `semguard server status`'s pid."""
    status = subprocess.run([semguard, "server", "status"], cwd=root, env=env, capture_output=True, text=True).stdout
    pid = status.split("pid ", 1)[1].split(",", 1)[0] if "pid " in status else None
    if pid is None:
        return None
    rss = subprocess.run(["ps", "-o", "rss=", "-p", pid], capture_output=True, text=True).stdout.strip()
    return int(rss) if rss else None


def git(*args, cwd):
    return subprocess.run(["git", *args], cwd=cwd, capture_output=True, text=True).stdout.strip()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--base", required=True)
    parser.add_argument("--new", required=True)
    parser.add_argument("--targets", required=True)
    parser.add_argument("--runs", type=int, default=9)
    parser.add_argument("--label", default="turns")
    parser.add_argument("--only", default="")
    parser.add_argument("--out", default=os.path.join(os.path.dirname(os.path.abspath(__file__)), "results"))
    options = parser.parse_args()
    builds = {"base": os.path.abspath(options.base), "new": os.path.abspath(options.new)}
    only = set(filter(None, options.only.split(",")))
    homes = tempfile.mkdtemp(prefix="semguard-turns-")
    started_at = datetime.datetime.now(datetime.timezone.utc)
    results = {
        "label": options.label,
        "started": started_at.isoformat(),
        "host": platform.node(),
        "machine": platform.machine(),
        "load_before": os.getloadavg(),
        "runs": options.runs,
        "builds": {name: {"path": path.replace(os.path.expanduser("~"), "~"), "version": subprocess.run([path, "--version"], capture_output=True, text=True).stdout.strip()} for name, path in builds.items()},
        "targets": {},
    }
    stamp = started_at.strftime("%Y-%m-%dT%H-%M-%SZ")
    out = os.path.join(options.out, f"{stamp}-{options.label}.json")
    os.makedirs(options.out, exist_ok=True)

    def environment(name, server):
        env = dict(os.environ)
        env["SEMGUARD_HOME"] = os.path.join(homes, name)
        env["SEMGUARD_SERVER"] = server
        return env

    def alternately(sample):
        """Runs `sample(build)` for each build, `runs` times, in an ABBA order."""
        samples = {name: [] for name in builds}
        for at in range(options.runs):
            order = ["base", "new"] if at % 2 == 0 else ["new", "base"]
            for name in order:
                samples[name].append(sample(name))
        return samples

    try:
        for target, edited in TARGETS:
            if only and target not in only:
                continue
            source = os.path.join(options.targets, target)
            entry = {"rev": git("rev-parse", "HEAD", cwd=source), "edit": edited}
            print(f"== {target}", flush=True)
            roots = {}
            for name in builds:
                roots[name] = os.path.join(homes, "trees", name, target)
                os.makedirs(os.path.dirname(roots[name]), exist_ok=True)
                subprocess.run(["cp", "-c", "-R", source, roots[name]], check=True)

            # The same violations, cold, in each build's own process.
            found = {}
            for name, semguard in builds.items():
                _, report, done = run(semguard, roots[name], ["check", "--no-cache", "--format", "json"], environment(name, "off"))
                if report is None:
                    raise SystemExit(f"{name} on {target}: {done.stderr.decode()[-2000:]}")
                found[name] = violations(report)
            entry["violations"] = {name: len(v) for name, v in found.items()}
            entry["same_violations"] = found["base"] == found["new"]
            print(f"   violations {entry['violations']} same={entry['same_violations']}", flush=True)

            def cold(name):
                wall, report, _ = run(builds[name], roots[name], ["check", "--no-cache", "--format", "json"], environment(name, "off"))
                return {"wall_ms": wall, "total_ms": report["timings_ms"]["total"]}

            entry["cold"] = alternately(cold)

            # Warm each build's server, then edit its copy and ask at once.
            for name in builds:
                for _ in range(2):
                    run(builds[name], roots[name], ["check", "--format", "json"], environment(name, "on"))
            comment = COMMENT[os.path.splitext(edited)[1]]
            edits = {name: 0 for name in builds}

            def edit(name):
                edits[name] += 1
                with open(os.path.join(roots[name], edited), "ab") as file:
                    file.write(f"\n{comment} turn {edits[name]}\n".encode())
                wall, report, _ = run(builds[name], roots[name], ["check", "--format", "json"], environment(name, "on"))
                server = report.get("server") or {}
                return {"wall_ms": wall, "total_ms": report["timings_ms"]["total"], "answer": server.get("answer"), "took_ms": server.get("took_ms")}

            entry["edit"] = alternately(edit)

            def declared(name):
                edits[name] += 1
                declare(os.path.join(roots[name], edited), edits[name])
                wall, report, _ = run(builds[name], roots[name], ["check", "--format", "json"], environment(name, "on"))
                server = report.get("server") or {}
                return {"wall_ms": wall, "total_ms": report["timings_ms"]["total"], "answer": server.get("answer"), "took_ms": server.get("took_ms")}

            entry["declare"] = alternately(declared)

            # Once the last edit's settled: the watcher's check of it is done too.
            for name in builds:
                run(builds[name], roots[name], ["check", "--format", "json"], environment(name, "on"))

            def reused(name):
                wall, report, _ = run(builds[name], roots[name], ["check", "--format", "json"], environment(name, "on"))
                server = report.get("server") or {}
                return {"wall_ms": wall, "answer": server.get("answer"), "took_ms": server.get("took_ms")}

            entry["reused"] = alternately(reused)
            entry["server_rss_kib"] = {name: server_rss_kib(builds[name], roots[name], environment(name, "on")) for name in builds}
            for name, semguard in builds.items():
                subprocess.run([semguard, "server", "stop"], cwd=roots[name], env=environment(name, "on"), capture_output=True)
                shutil.rmtree(roots[name], ignore_errors=True)

            results["targets"][target] = entry
            for point in ("cold", "edit", "declare", "reused"):
                medians = {name: statistics.median(s["wall_ms"] for s in entry[point][name]) for name in builds}
                print(f"   {point:<12} base {medians['base']:8.1f} ms   new {medians['new']:8.1f} ms", flush=True)
            print(f"   server rss   base {entry['server_rss_kib']['base']} KiB   new {entry['server_rss_kib']['new']} KiB", flush=True)
            results["load_after"] = os.getloadavg()
            with open(out, "w") as file:
                json.dump(results, file, indent=1)
    finally:
        shutil.rmtree(homes, ignore_errors=True)
    print(f"wrote {out}")


if __name__ == "__main__":
    sys.exit(main())
