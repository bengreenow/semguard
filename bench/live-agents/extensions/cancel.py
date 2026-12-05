#!/usr/bin/env python3
"""Cancel a real pi RPC turn after its edit, then finish a new prompt in the very same session."""

import argparse
import json
import os
import queue
import shutil
import signal
import subprocess
import tempfile
import threading
import time
from pathlib import Path

from fixture import calls, checker, project
from hosts import command, profile
from provider import DIRTY, OK, Script, endpoint
from run import PACKAGES


class PausedReply(Script):
    def __init__(self):
        super().__init__("finding", "pi")
        self.edit_returned = threading.Event()
        self.release = threading.Event()

    def complete(self, body):
        reply = super().complete(body)
        if len(self.requests) == 2:
            self.edit_returned.set()
            self.release.wait(timeout=8)
        return reply


def turn(candidate, package, enabled):
    script = PausedReply()
    cli = shutil.which("pi")
    if not cli:
        raise FileNotFoundError("pi")
    with tempfile.TemporaryDirectory(prefix="semguard-cancel-", dir="/tmp") as tmp, endpoint(script) as url:
        base = Path(tmp).resolve()
        env = profile(base, cli)
        repo = project(base, "finding", env)
        checker(base, candidate, "finding", env)
        script.file = str(repo / "src/lib.rs")
        cmd = command("pi", cli, env, package if enabled else None, url, script)
        cmd = cmd[:cmd.index("--mode")] + ["--mode", "rpc"]
        proc = subprocess.Popen(cmd, cwd=repo, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                stderr=subprocess.DEVNULL, start_new_session=True)
        events = queue.Queue()

        def read():
            for line in proc.stdout:
                if line.startswith(b"{"):
                    events.put(json.loads(line))

        reader = threading.Thread(target=read, daemon=True)
        reader.start()

        def send(kind, **fields):
            proc.stdin.write((json.dumps({"type": kind, **fields}) + "\n").encode())
            proc.stdin.flush()

        def until_settled():
            deadline = time.monotonic() + 7
            while time.monotonic() < deadline:
                event = events.get(timeout=max(0.01, deadline - time.monotonic()))
                if event["type"] == "agent_settled":
                    return event["aborted"]
            raise TimeoutError("pi didn't settle")

        try:
            send("prompt", message=script.prompt())
            if not script.edit_returned.wait(7) or Path(script.file).read_text() != DIRTY:
                raise ValueError("host did not make the edit before cancellation")
            send("abort")
            aborted = until_settled()
            at_abort = len(calls(base, "pi")[0])
            script.release.set()
            send("prompt", message="Do not edit the fixture any further; reply " + OK)
            aborted_again = until_settled()
            phases, _, survivors = calls(base, "pi")
            ok = (aborted and not aborted_again and len(script.requests) == 3 and
                  not any(r["sawFinding"] for r in script.requests) and not script.errors and
                  at_abort == int(enabled) and len(phases) == 3 * int(enabled) and
                  Path(script.file).read_text() == DIRTY and survivors == 0)
            return dict(status="pass" if ok else "fail", firstAborted=aborted, nextAborted=aborted_again,
                        checksAtAbort=at_abort, checker=phases, requests=script.requests)
        finally:
            script.release.set()
            proc.stdin.close()
            try:
                proc.wait(timeout=1)
            except subprocess.TimeoutExpired:
                os.killpg(proc.pid, signal.SIGKILL)
                proc.wait(timeout=2)
            reader.join(timeout=1)


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--host", required=True)
    p.add_argument("--semguard", type=Path, required=True)
    p.add_argument("--packages", type=Path, default=PACKAGES)
    args = p.parse_args()
    bad = False
    for enabled in [False, True]:
        try:
            row = turn(args.semguard.resolve(strict=True), args.packages.resolve() / "pi-semguard", enabled)
        except (OSError, ValueError, queue.Empty, subprocess.SubprocessError) as err:
            row = dict(status="fail", reason=type(err).__name__)
        print(json.dumps(dict(host=args.host, agent="pi", provider="fixture/loopback", case="rpc-abort-then-prompt",
                              enabled=enabled, **row)), flush=True)
        bad |= row["status"] != "pass"
    return int(bad)


if __name__ == "__main__":
    raise SystemExit(main())
