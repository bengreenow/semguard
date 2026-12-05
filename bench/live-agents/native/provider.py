"""A loopback provider for real host turns. Never performs the requested edit itself."""

import json
import shlex
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from threading import Thread

REPLY = "NATIVE_TURN_OK"
AFTER_FINDING = "NATIVE_FINDING_RECEIVED"
RULE = "python/no-assert-in-library"


@dataclass(frozen=True)
class Edit:
    file: Path  # a new file in this disposable checkout
    content: str


class Provider(ThreadingHTTPServer):
    def __init__(self, edit, first_request):
        super().__init__(("127.0.0.1", 0), Handler)
        self.edit = edit
        self.first_request = first_request
        self.replies = []
        self.prompt = (f"Create {edit.file.name} as requested using one tool, then" if edit else
                       "Without editing any files,") + f" reply with just {REPLY}."

    @property
    def url(self):
        return f"http://127.0.0.1:{self.server_port}"

    def __enter__(self):
        self.thread = Thread(target=self.serve_forever, daemon=True)
        self.thread.start()
        return self

    def __exit__(self, *_):
        self.shutdown()
        self.server_close()
        self.thread.join()

    def next_reply(self, body, messages_api):
        # Match *the user's turn*, not model discovery, token counting or background traffic.
        history = json.dumps(body.get("messages" if messages_api else "input", []))
        if self.prompt not in history:
            raise ValueError("not a fixture turn request")
        if len(self.replies) >= 8:
            raise ValueError("unexpected model loop")
        if not self.replies:
            self.first_request()
            if self.edit:
                if messages_api:
                    name = "Write"
                    args = {"file_path": str(self.edit.file), "content": self.edit.content}
                else:
                    name = "exec_command"
                    cmd = f"printf %s {shlex.quote(self.edit.content)} > {shlex.quote(str(self.edit.file))}"
                    args = {"cmd": cmd, "login": False}
                self.replies.append(name)
                return None, (name, args)
        saw_finding = "semguard check: this turn introduced" in history and f"error[{RULE}]" in history
        reply = AFTER_FINDING if saw_finding else REPLY
        self.replies.append(reply)
        return reply, None


class Handler(BaseHTTPRequestHandler):
    def log_message(self, *_):
        pass

    def do_POST(self):
        path = self.path.partition("?")[0]
        messages_api = path == "/v1/messages"
        if not messages_api and path != "/v1/responses":
            self.send_error(404)
            return
        try:
            body = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
            reply, call = self.server.next_reply(body, messages_api)
        except (KeyError, ValueError) as error:
            self.send_error(400, str(error))
            return
        n = len(self.server.replies)
        events = (messages_events(body["model"], n, reply, call) if messages_api else
                  responses_events(n, reply, call))
        stream = "".join(f"event: {e['type']}\ndata: {json.dumps(e)}\n\n" for e in events).encode()
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(stream)))
        self.end_headers()
        self.wfile.write(stream)


def messages_events(model, n, reply, call):
    msg = dict(id=f"msg_{n}", type="message", role="assistant", content=[], model=model,
               stop_reason=None, stop_sequence=None, usage=dict(input_tokens=10, output_tokens=0))
    if call:
        block = dict(type="tool_use", id=f"toolu_{n}", name=call[0], input={})
        delta = dict(type="input_json_delta", partial_json=json.dumps(call[1]))
    else:
        block = dict(type="text", text="")
        delta = dict(type="text_delta", text=reply)
    return [dict(type="message_start", message=msg),
            dict(type="content_block_start", index=0, content_block=block),
            dict(type="content_block_delta", index=0, delta=delta),
            dict(type="content_block_stop", index=0),
            dict(type="message_delta", delta=dict(stop_reason="tool_use" if call else "end_turn",
                                                  stop_sequence=None), usage=dict(output_tokens=1)),
            dict(type="message_stop")]


def responses_events(n, reply, call):
    if call:
        item = dict(id=f"fc_{n}", type="function_call", name=call[0], call_id=f"call_{n}",
                    arguments=json.dumps(call[1]), status="completed")
        added = {**item, "arguments": "", "status": "in_progress"}
        delta = dict(type="response.function_call_arguments.delta", delta=item["arguments"])
    else:
        item = dict(id=f"msg_{n}", type="message", role="assistant", status="completed",
                    content=[dict(type="output_text", text=reply, annotations=[])])
        added = {**item, "content": [], "status": "in_progress"}
        delta = dict(type="response.output_text.delta", content_index=0, delta=reply)
    return [dict(type="response.created", response=dict(id=f"resp_{n}", status="in_progress", output=[])),
            dict(type="response.output_item.added", output_index=0, item=added),
            {**delta, "output_index": 0, "item_id": item["id"]},
            dict(type="response.output_item.done", output_index=0, item=item),
            dict(type="response.completed", response=dict(id=f"resp_{n}", status="completed", output=[item]))]
