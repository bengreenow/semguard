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
from run import PACKAGES, binary_digest, plugin_digest


class PausedReply(Script):
    def __init__(self, pause_model):
        super().__init__("finding", "pi")
        self.pause_model = pause_model
        self.edit_returned = threading.Event()
        self.release = threading.Event()

    def complete(self, body):
        reply = super().complete(body)
        if len(self.requests) == 2:
            self.edit_returned.set()
            if self.pause_model:
                self.release.wait(timeout=8)
        return reply


def wait_for_inherited_pipe(base):
    deadline = time.monotonic() + 5
    while time.monotonic() < deadline:
        if (base / "helper.pid").is_file():
            leader = int((base / "calls").read_text().splitlines()[-1])
            try:
                os.kill(leader, 0)
            except ProcessLookupError:
                os.kill(int((base / "helper.pid").read_text()), 0)  # abort while the helper still owns the pipes
                return
        time.sleep(0.01)
    raise TimeoutError("no checker exit before cancellation")


def turn(candidate, package, enabled, during_check):
    script = PausedReply(pause_model=not during_check)
    cli = shutil.which("pi")
    if not cli:
        raise FileNotFoundError("pi")
    with tempfile.TemporaryDirectory(prefix="semguard-cancel-", dir="/tmp") as tmp, endpoint(script) as url:
        base = Path(tmp).resolve()
        env = profile(base, cli)
        repo = project(base, "finding", env)
        checker(base, candidate, "held-pipe" if during_check else "finding", env)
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
            replied = False
            deadline = time.monotonic() + 7
            while time.monotonic() < deadline:
                event = events.get(timeout=max(0.01, deadline - time.monotonic()))
                if event["type"] == "message_end" and event["message"]["role"] == "assistant":
                    msg = event["message"]
                    replied = msg["stopReason"] == "stop" and any(p.get("text") == OK for p in msg["content"])
                if event["type"] == "agent_settled":
                    return event["aborted"], replied
            raise TimeoutError("pi didn't settle")

        try:
            send("prompt", message=script.prompt())
            if not script.edit_returned.wait(7) or Path(script.file).read_text() != DIRTY:
                raise ValueError("host did not make the edit before cancellation")
            if during_check:
                wait_for_inherited_pipe(base)
            start = time.monotonic()
            send("abort")
            aborted, _ = until_settled()
            abort_ms = round(1000 * (time.monotonic() - start))
            at_abort, _, survivors_at_abort = calls(base, "pi")
            script.release.set()
            send("prompt", message="Do not edit the fixture any further; reply " + OK)
            aborted_again, next_reply = until_settled()
            phases, _, survivors = calls(base, "pi")
            ok = (aborted and not aborted_again and next_reply and len(script.requests) == 3 and
                  not any(r["sawFinding"] for r in script.requests) and not script.errors and
                  len(at_abort) == (2 if during_check else int(enabled)) and len(phases) == len(at_abort) + 2 * int(enabled) and
                  Path(script.file).read_text() == DIRTY and survivors_at_abort == 0 and survivors == 0)
            return dict(status="pass" if ok else "fail", firstAborted=aborted, nextAborted=aborted_again,
                        checksAtAbort=len(at_abort), abortToSettleMs=abort_ms, survivingAtAbort=survivors_at_abort,
                        nextReplyOK=next_reply, checker=phases, requests=script.requests)
        finally:
            script.release.set()
            proc.stdin.close()
            try:
                proc.wait(timeout=1)
            except subprocess.TimeoutExpired:
                os.killpg(proc.pid, signal.SIGKILL)
                proc.wait(timeout=2)
            reader.join(timeout=1)
            if during_check:
                calls(base, "pi")  # clean up even a failed probe's uniquely identified helper


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--host", required=True)
    p.add_argument("--semguard", type=Path, required=True)
    p.add_argument("--packages", type=Path, default=PACKAGES)
    p.add_argument("--during-check", action="store_true",
                   help="enabled only: abort at Stop after the checker exited with a helper on its pipes")
    args = p.parse_args()
    binary = args.semguard.resolve(strict=True)
    package = args.packages.resolve() / "pi-semguard"
    provenance = dict(schemaVersion=1, binarySHA256=binary_digest(binary), pluginSHA256=plugin_digest(package))
    bad = False
    for enabled in ([True] if args.during_check else [False, True]):
        try:
            row = turn(binary, package, enabled, args.during_check)
        except (OSError, ValueError, queue.Empty, subprocess.SubprocessError) as err:
            row = dict(status="fail", reason=type(err).__name__)
        print(json.dumps(dict(host=args.host, agent="pi", provider="fixture/loopback", case="rpc-abort-at-check" if args.during_check else "rpc-abort-then-prompt",
                              enabled=enabled, **provenance, **row)), flush=True)
        bad |= row["status"] != "pass"
    return int(bad)


if __name__ == "__main__":
    raise SystemExit(main())
