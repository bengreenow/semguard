"""Default-server path, including a deliberately unresponsive *private* daemon."""

import json
import re
import signal
import subprocess
import time
from contextlib import contextmanager
from pathlib import Path


@contextmanager
def private_daemon(mode, candidate, repo, env, script):
    stats = {}
    if mode == "off":
        yield stats
        return
    del env["SEMGUARD_SERVER"]  # test the installed default, not a forced protocol
    if Path(env["SEMGUARD_HOME"]).exists() or "CI" in env:
        raise ValueError("expected a fresh private server home and no CI")

    def cli(*args):
        return subprocess.run([candidate, *args], env=env, cwd=repo, stdin=subprocess.DEVNULL,
                              capture_output=True, text=True, timeout=5)

    owned = None
    suspended = False
    try:
        if mode in ("warm", "busy", "busy-stop"):
            # Keep an actual child handle. Never send a signal to a PID read from a status file.
            owned = subprocess.Popen([candidate, "server"], env=env, cwd=repo, start_new_session=True,
                                     stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
            deadline = time.monotonic() + 5
            while f", pid {owned.pid}," not in cli("server", "status").stdout:
                if time.monotonic() >= deadline or owned.poll() is not None:
                    raise ValueError("private daemon did not start")
                time.sleep(0.05)
            prewarm = cli("--root", repo, "check", "--format", "json")
            stats["prewarm"] = json.loads(prewarm.stdout)["server"]["answer"]
            def pause():
                nonlocal suspended
                owned.send_signal(signal.SIGSTOP)
                suspended = True

            if mode == "busy":
                pause()
            elif mode == "busy-stop":
                # Prompt hook succeeded. Suspend before the actual model-requested edit.
                script.before_first_reply = pause
        yield stats
    finally:
        try:
            if suspended:
                owned.send_signal(signal.SIGCONT)
            status = cli("server", "status").stdout
            stats["watchingFixture"] = str(repo) in status and "watching" in status
            counts = re.search(r"(\d+) checks, (\d+) reused", status)
            if counts:
                stats["checks"], stats["reused"] = map(int, counts.groups())
        finally:
            # Cold mode's launcher also uses this unique SEMGUARD_HOME/socket.
            try:
                cli("server", "stop").check_returncode()
            finally:
                if owned is not None:
                    try:
                        owned.wait(timeout=2)
                    except subprocess.TimeoutExpired:
                        owned.kill()
                        owned.wait(timeout=2)
            deadline = time.monotonic() + 2
            while "No server is running." not in cli("server", "status").stdout:
                if time.monotonic() >= deadline:
                    raise ValueError("private daemon did not stop")
                time.sleep(0.05)
            stats["stopped"] = True
