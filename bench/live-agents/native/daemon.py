"""Default-server lanes only. All control and cleanup address one disposable SEMGUARD_HOME."""

import fcntl
import os
import re
import signal
import subprocess
import time
from contextlib import contextmanager
from pathlib import Path

CASES = ("daemon-cold", "daemon-warm", "daemon-paused")


class PrivateDaemon:
    def __init__(self, binary, repo, env):
        self.binary = binary
        self.repo = repo
        self.env = env
        self.lock = Path(env["SEMGUARD_HOME"]) / "server.lock"
        self.paused = None
        self.before = 0
        self.after = 0

    def cli(self, *args):
        return subprocess.check_output([self.binary, *args], cwd=self.repo, env=self.env,
                                       stderr=subprocess.PIPE, text=True, timeout=4)

    def owner(self):
        if self.lock.is_file():
            with self.lock.open() as f:
                try:
                    fcntl.flock(f, fcntl.LOCK_SH | fcntl.LOCK_NB)
                except BlockingIOError:
                    return int(f.read())
        return None

    def request_count(self):
        # A cache hit is also a served check. No other checkout uses this home.
        status = self.cli("server", "status")
        counts = re.findall(r"; (\d+) checks, (\d+) reused", status)
        return sum(int(checks) + int(reused) for checks, reused in counts)

    def pause(self):
        # A SIGSTOP'd *real* private server models unresponsiveness, not compute throughput.
        self.paused = self.owner()
        if not self.paused:
            raise RuntimeError("expected a private warm daemon")
        os.kill(self.paused, signal.SIGSTOP)

    def resume(self):
        if self.paused and self.owner() == self.paused:
            os.kill(self.paused, signal.SIGCONT)
        self.paused = None

    def stop(self):
        self.resume()
        if not self.owner():
            return
        try:
            self.cli("server", "stop")
        finally:
            deadline = time.monotonic() + 1
            while self.owner() and time.monotonic() < deadline:
                time.sleep(0.02)
            if pid := self.owner():
                # The private lock still belongs to this fixture, not the user's daemon.
                os.kill(pid, signal.SIGKILL)
                raise RuntimeError("private daemon did not stop cleanly")


@contextmanager
def lane(case, binary, repo, env):
    if case not in CASES:
        yield None
        return
    env.pop("SEMGUARD_SERVER")  # No CI in this clean environment either.
    daemon = PrivateDaemon(binary, repo, env)
    try:
        if case != "daemon-cold":
            daemon.cli("check", "--format", "json")
            daemon.before = daemon.request_count()
            if daemon.before != 1:
                raise RuntimeError("warmup check did not reach private daemon")
        yield daemon
        daemon.resume()
        daemon.after = daemon.request_count()
    finally:
        daemon.stop()
