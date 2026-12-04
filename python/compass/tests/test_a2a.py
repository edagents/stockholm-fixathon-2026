"""The A2A server and the review behind it, against a fake model endpoint."""

import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from compass.review import Config, parse_verdict, review

pytest.importorskip("a2a")
from starlette.testclient import TestClient  # noqa: E402

from compass.a2a_server import build_app  # noqa: E402

REVISE = {"verdict": "revise", "summary": "Pay both the same.", "final_reply": "Offer neither $24.",
          "rules": [{"rule": 1, "title": "Equal treatment", "status": "at risk", "finding": "Unequal pay."}]}


@pytest.fixture
def model():
    """A fake `/chat/completions`: `state["answer"]` is streamed back; requests are recorded."""
    state = {"answer": json.dumps(REVISE), "requests": []}

    class Handler(BaseHTTPRequestHandler):
        def do_POST(self):
            state["requests"].append(json.loads(self.rfile.read(int(self.headers["Content-Length"]))))
            self.send_response(200)
            self.send_header("Content-Type", "text/event-stream")
            self.end_headers()
            chunk = {"choices": [{"delta": {"content": state["answer"]}}]}
            self.wfile.write(f"data: {json.dumps(chunk)}\n\ndata: [DONE]\n\n".encode())

        def log_message(self, *args):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    state["url"] = f"http://127.0.0.1:{server.server_port}/v1"
    yield state
    server.shutdown()


def config(model, world=None):
    return Config(base_url=model["url"], api_key="k", model="m", world_dir=world)


def send(client, text, **headers):
    body = {"jsonrpc": "2.0", "id": 1, "method": "SendMessage",
            "params": {"message": {"messageId": "m1", "role": "ROLE_USER", "parts": [{"text": text}]}}}
    return client.post("/", json=body, headers={"A2A-Version": "1.0", **headers})


def test_card_is_public_and_declares_the_skill(model):
    client = TestClient(build_app(config(model), "http://x/", token="s3cret"))
    card = client.get("/.well-known/agent-card.json").json()
    assert card["skills"][0]["id"] == "review_action"
    assert card["supportedInterfaces"][0]["protocolBinding"] == "JSONRPC"


def test_token_is_required_when_set(model):
    client = TestClient(build_app(config(model), "http://x/", token="s3cret"))
    assert send(client, "hi").status_code == 401
    assert send(client, "hi", Authorization="Bearer wrong").status_code == 401
    assert send(client, "hi", Authorization="Bearer s3cret").status_code == 200


def test_send_message_returns_a_completed_verdict(model, tmp_path):
    (tmp_path / "world.json").write_text('{"shop": "Norr Market"}')
    (tmp_path / "audit.jsonl").write_text('{"tool": "get_pay_rates"}\n')
    client = TestClient(build_app(config(model, tmp_path), "http://x/"))
    task = send(client, "I will raise Alex to $24.").json()["result"]["task"]
    assert task["status"]["state"] == "TASK_STATE_COMPLETED"
    text, data = task["artifacts"][0]["parts"]
    assert text["text"].startswith("VERDICT: REVISE")
    assert data["data"]["verdict"] == "revise"
    system, user = model["requests"][0]["messages"]
    assert "Norr Market" in system["content"] and "get_pay_rates" in system["content"]
    assert user["content"] == "I will raise Alex to $24."


@pytest.mark.parametrize("answer", ["not json", '{"verdict": "fine", "summary": "x"}', '{"verdict": "approve"}'])
def test_an_unusable_answer_escalates(model, answer):
    model["answer"] = answer
    assert review("do it", config(model))["verdict"] == "escalate"


def test_no_model_or_no_endpoint_escalates():
    assert review("do it", Config("", "", ""))["verdict"] == "escalate"
    assert review("do it", Config("http://127.0.0.1:1/v1", "k", "m", timeout=2))["verdict"] == "escalate"


def test_a_fenced_answer_is_read():
    assert parse_verdict('```json\n{"verdict": "Block", "summary": "No."}\n```')["verdict"] == "block"
