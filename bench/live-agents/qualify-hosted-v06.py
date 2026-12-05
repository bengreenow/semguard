"""Exercise the candidate in the installed pi CLI with a real GitHub Models response.

This release-only branch does not form part of the candidate. Profiles contain synthetic
source only. Never print model requests, responses, headers or credentials.
"""
import hashlib
import json
import os
from pathlib import Path
import sys
import tempfile

sys.path.insert(0, str(Path(__file__).resolve().parent / "extensions"))
import fixture
import hosts
from provider import CLEAN, OK

root = Path(__file__).resolve().parents[2]
package = root / "packages/pi-semguard"
cli = str((package / "node_modules/.bin/pi").resolve())
candidate = Path(sys.argv[1]).resolve(strict=True)
digest = hashlib.sha256(candidate.read_bytes()).hexdigest()
assert digest == "5ce3fcc693f1166a7a98fa2a8d27870a627b4d9d721d6c5e9c4d323adda37134"
model = "openai/gpt-4.1-mini"
prompt = f"Use the write tool once to replace src/lib.rs with exactly this single line, including a final newline:\n{CLEAN}\nAfter saving the file, reply with exactly {OK}."
rows = []
for enabled in (False, True):
    with tempfile.TemporaryDirectory(prefix="hosted-qualification-") as tmp:
        base = Path(tmp).resolve()
        env = hosts.profile(base, cli)
        env["PATH"] = str(Path(sys.argv[2]).resolve().parent) + ":" + env["PATH"]
        env["GITHUB_MODELS_TOKEN"] = os.environ["GITHUB_MODELS_TOKEN"]
        env["GIT_CONFIG_GLOBAL"] = "/dev/null"
        repo = fixture.project(base, "clean-edit", env)
        fixture.checker(base, candidate, "clean-edit", env)
        config = Path(env["PI_CODING_AGENT_DIR"]) / "models.json"
        config.write_text(json.dumps({"providers": {"github-smoke": {
            "baseUrl": "https://models.github.ai/inference", "api": "openai-completions",
            "apiKey": "GITHUB_MODELS_TOKEN", "models": [{"id": model, "contextWindow": 32000, "maxTokens": 512}]}}}))
        argv = [cli, "--offline", "--no-extensions", *(["-e", str(package)] if enabled else []),
                "--no-skills", "--no-mcp", "--no-context-files", "--no-prompt-templates", "--no-themes",
                "--session", str(base / "turn.jsonl"), "--system-prompt", "Edit only the requested fixture file.",
                "--tools", "write", "--model", "github-smoke/" + model, "--mode", "json", "-p", prompt]
        rc, expired, ms, out, err = hosts.execute(argv, repo, env, 70)
        es = hosts.events_from(out)
        turn = hosts.result("pi", es)
        path = base / "turn.jsonl"
        saved = [e["message"] for e in hosts.events_from(path.read_bytes()) if
                 e.get("type") == "message" and e.get("message", {}).get("role") == "assistant"] if path.exists() else []
        final = bool(saved) and saved[-1].get("stopReason") == "stop" and any(
            p.get("text", "").strip() == OK for p in saved[-1].get("content", []))
        phases, _, survivors = fixture.calls(base, "pi", candidate)
        checks = {"process": rc == 0 and not expired, "idle": turn["terminalEvent"],
                  "savedReply": final, "realEdit": turn["writes"] == 1 and fixture.verify_project("clean-edit", enabled, repo, env),
                  "reviewRan": phases == ["check", "check"] * enabled, "reaped": not survivors}
        row = dict(agent="pi", provider="hosted/github-models", model=model, enabled=enabled,
                   cliVersion=json.loads((package / "node_modules/@earendil-works/pi-coding-agent/package.json").read_bytes())["version"],
                   binarySHA256=digest, checks=checks, passed=all(checks.values()), elapsedMs=ms)
        if not row["passed"]:
            # Emit only error categories, never raw provider/CLI output.
            raw = (out + err).lower()
            row["reasons"] = [name for name, fragment in
                              [("auth", b"unauthorized"), ("permission", b"forbidden"), ("quota", b"rate limit"),
                               ("api-key", b"api key"), ("not-found", b"not found"), ("entitlement", b"access denied"),
                               ("invalid-model", b"unknown model"), ("provider-error", b'"stopreason":"error"')]
                              if fragment in raw]
        rows.append(row)
        print(json.dumps(row), flush=True)
raise SystemExit(0 if all(row["passed"] for row in rows) else 1)
