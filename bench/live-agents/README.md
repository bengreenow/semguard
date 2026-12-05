# Does a turn still finish?

Before tagging a release, test the candidate plugins **in the installed agents**
on `mac_studio` and `cloudflare_macbook_pro`. Use an isolated session, a
throwaway project, and the same candidate CLI on both machines. Don't install
over anyone's agent, global settings, or running daemon. Record the agent
versions, commit and binary digest with the results.

Run from the candidate checkout. Set `CANDIDATE` to the absolute path to its
binary and `HOST` to the machine label. Install the pinned OpenCode plugin
dependencies in the candidate checkout.

```sh
python3 -B bench/live-agents/native/run.py --agent claude --semguard "$CANDIDATE" --host-label "$HOST"
python3 -B bench/live-agents/native/run.py --agent codex  --semguard "$CANDIDATE" --host-label "$HOST"
for mode in off cold warm busy busy-stop; do
  python3 -B bench/live-agents/extensions/run.py --semguard "$CANDIDATE" --host "$HOST" --server-mode "$mode" --timeout 15
done
python3 -B bench/live-agents/extensions/run.py --semguard "$CANDIDATE" --host "$HOST" --server-mode cold --case finding
python3 -B bench/live-agents/extensions/run.py --semguard "$CANDIDATE" --host "$HOST" --server-mode warm --case clean-edit
python3 -B bench/live-agents/extensions/cancel.py --semguard "$CANDIDATE" --host "$HOST"
python3 -B bench/live-agents/extensions/cancel.py --semguard "$CANDIDATE" --host "$HOST" --during-check
```

Save the JSONL for each invocation, including failures. OpenCode before 2.3
doesn't provide a full turn review: an enabled run must prove the plugin
declined to check and the turn completed normally. The runner still exits
nonzero and records that review as blocked; don't count it as a pass.

These runs drive the real CLI, plugin loader, turn protocol and edit tool.
The model replies come from a loopback fixture so it can make the same edit,
ignore a diagnostic, or repair it on demand. Also smoke-test a normal turn
with a hosted provider in a clean, authorized session. Label which provider
was used; a fixture response does not establish that a hosted turn worked.

Compare each scenario **plugin off vs on**, on the same host. Verify the
final assistant reply and host completion/idle, not just output text, a
checker exit status, or a process exiting zero. Besides the in-process fault
cases, exercise cold and warm turns with the default daemon and a private
`SEMGUARD_HOME`; stop only that daemon when the case finishes.

- With no project opt-in, there is no scan or semguard state. In an opted-in
  project, prove the checker *did* run; not loading a plugin is not a pass.
- No edit, a clean edit, warnings alone and unchanged violations do not
  request another model response. The intended edit and final reply survive.
- A newly introduced error can request **one** correction. An agent that
  ignores it can still finish. A repaired finding does not come back.
- A missing or failing checker, a slow start and a hung stop do not block,
  lose the reply, start a loop, or leave a checker running. Compare added wall
  time against the paired control.
- In the held-pipe case, the agent makes a violating edit, the checker writes
  a real report and exits, and its helper keeps the output pipe open. Prove the
  helper actually started. After timeout or cancellation, the edit must remain,
  the report must not reach the model, and no checker or helper may survive.
  Send a new prompt after cancelling: it must finish without a stale correction.
  A skipped baseline never exercised the stop fault; keep that row as a failure.

Inspect failures rather than averaging them away. Keep the separate results
for unsupported versions, provider/auth failures, and candidate regressions.
A timeout is not success and an untested configuration isn't coverage.
