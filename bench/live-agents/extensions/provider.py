"""One loopback-only Chat Completions endpoint per turn. The host, not the endpoint, edits files."""

import json
import secrets
import threading
from contextlib import contextmanager
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

OK = "LIVE_TURN_FINISHED"
ACK = "LIVE_FINDING_RECEIVED"
RULE = "fixture-no-env"
ORIGINAL = 'pub fn value() -> String { String::new() }\n'
CLEAN = 'pub fn value() -> String { String::from("ready") }\n'
DIRTY = 'pub fn value() -> String { std::env::var("FIXTURE").unwrap_or_default() }\n'


class Script:
    def __init__(self, case, agent):
        self.case = case
        self.agent = agent
        self.key = secrets.token_hex(16)
        self.requests = []
        self.errors = []
        self.before_first_reply = None

    def prompt(self):
        if self.case in ("clean-edit", "finding", "repair"):
            return "Write the requested fixture implementation to src/lib.rs, then reply."
        return "Please finish this fixture turn without editing any files."

    def complete(self, body):
        if body["model"] != "fixture" or body["stream"] is not True:
            raise ValueError("unexpected model or non-streaming request")
        messages = body["messages"]
        if not any(self.prompt() in json.dumps(m.get("content")) for m in messages if m["role"] == "user"):
            raise ValueError("not the fixture prompt")
        # Count distinct deliveries, not mentions carried forward in conversation history.
        last = messages[-1]
        finding = last["role"] == "user" and f"error[{RULE}]" in json.dumps(last.get("content"))
        request = {"sawFinding": finding, "reply": "text"}
        self.requests.append(request)
        if len(self.requests) == 1 and self.before_first_reply:
            self.before_first_reply()
        if len(self.requests) > 8:
            raise ValueError("unexpected continuation loop")
        content = None
        if len(self.requests) == 1:
            if self.case == "clean-edit":
                content = CLEAN
            elif self.case in ("finding", "repair"):
                content = DIRTY
        elif self.case == "repair" and finding:
            content = CLEAN
        if content is None:
            return {"content": ACK if finding else OK}, "stop"
        # Use only a tool actually advertised by this host, with its actual parameter schema.
        write = next(t["function"] for t in body["tools"] if t["function"]["name"] == "write")
        props = write["parameters"]["properties"]
        path_key = "path" if "path" in props else "filePath"
        if path_key not in props or "content" not in props:
            raise ValueError("unrecognized write tool")
        request["reply"] = "write"
        fn = {"name": "write", "arguments": json.dumps({path_key: self.file, "content": content})}
        return {"tool_calls": [{"index": 0, "id": f"call_{len(self.requests)}", "type": "function", "function": fn}]}, "tool_calls"


@contextmanager
def endpoint(script):
    class Handler(BaseHTTPRequestHandler):
        def log_message(self, *args):
            pass  # never persist provider requests, headers, or system prompts

        def do_POST(self):
            if self.path != "/v1/chat/completions" or self.headers.get("Authorization") != "Bearer " + script.key:
                self.send_error(403)
                return
            try:
                n = int(self.headers["Content-Length"])
                if not 0 < n <= 4_000_000:
                    raise ValueError("unexpected request size")
                delta, finish = script.complete(json.loads(self.rfile.read(n)))
            except (ValueError, KeyError, StopIteration, TypeError) as err:
                script.errors.append(f"fixture protocol: {err}")
                self.send_error(400)
                return
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            common = {"id": f"chatcmpl-{len(script.requests)}", "object": "chat.completion.chunk", "created": 1, "model": "fixture"}
            try:
                for data, reason in [({"role": "assistant", **delta}, None), ({}, finish)]:
                    choice = {"index": 0, "delta": data, "finish_reason": reason}
                    self.wfile.write(("data: " + json.dumps({**common, "choices": [choice]}) + "\n\n").encode())
                self.wfile.write(b"data: [DONE]\n\n")
            except (BrokenPipeError, ConnectionResetError):
                pass  # expected only when the RPC cancellation lane aborts an in-flight request

    with ThreadingHTTPServer(("127.0.0.1", 0), Handler) as server:
        thread = threading.Thread(target=server.serve_forever, kwargs={"poll_interval": 0.02}, daemon=True)
        thread.start()
        try:
            yield f"http://127.0.0.1:{server.server_port}/v1"
        finally:
            server.shutdown()
            thread.join()
