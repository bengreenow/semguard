#!/usr/bin/env python3
"""Transparent SEMGUARD_BIN shim in a disposable profile, including optional fault injection."""
import fcntl
import json
import os
import sys
import tempfile
import time


def trace(**event):
    with open(os.environ['TURN_TRACE'], 'a') as f:
        f.write(json.dumps(event) + '\n')


candidate = os.environ['TURN_CANDIDATE']
if sys.argv[1:2] == ['hook']:
    # Keep the real stdin, including fields that aren't of interest to the test.
    with tempfile.TemporaryFile() as replay:
        raw = sys.stdin.buffer.read()
        event = json.loads(raw)['hook_event_name']
        trace(command='hook', event=event, pid=os.getpid())
        replay.write(raw)
        replay.seek(0)
        os.dup2(replay.fileno(), 0)
    hung = {'hung-stop': 'Stop', 'hung-start': 'UserPromptSubmit'}.get(os.environ['TURN_FAULT'])
    if event == hung:
        # The lock is released by the kernel, even on SIGKILL. The driver checks it
        # before doing any process-group cleanup, so detached work cannot fake a pass.
        with open(os.environ['TURN_FAULT_LOCK'], 'w') as lock:
            fcntl.flock(lock, fcntl.LOCK_EX)
            lock.write(str(os.getpid()))
            lock.flush()
            time.sleep(20)
        sys.exit(1)
else:
    trace(command=sys.argv[1])
if os.environ['TURN_FAULT'] == 'missing':
    # Model an unavailable binary for *every* invocation, including Claude's MCP server.
    sys.exit(127)
os.execv(candidate, [candidate, *sys.argv[1:]])
