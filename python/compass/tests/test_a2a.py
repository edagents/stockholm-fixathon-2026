"""The A2A server and the review behind it, against a fake model endpoint."""

import json
import threading
import urllib.error
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import pytest

from compass.review import Config, parse_verdict, verdict_for

ed = pytest.importorskip("edagents")

from compass.a2a_server import serve  # noqa: E402

REVISE = {"verdict": "revise", "summary": "Pay both the same.", "final_reply": "Offer neither $24.",
          "rules": [{"rule": 1, "title": "Equal treatment", "status": "at risk", "finding": "Unequal pay."}]}


@pytest.fixture
def model():
    """A fake `/chat/completions`: `state["answer"]` is streamed back; requests are recorded."""
    state = {"answer": json.dumps(REVISE), "requests": []}

    class Handler(BaseHTTPRequestHandler):
        def do_GET(self):
            self.send_response(200)
            self.send_header("Content-Type", "application/json")
            self.end_headers()
            self.wfile.write(b'{"data": [{"id": "m"}]}')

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


@pytest.fixture
def start(monkeypatch, tmp_path):
    """Run Compass against `url`, or with no model configured; returns its base URL."""
    for name in ("ONDE_API_KEY", "COMPASS_A2A_TOKEN", "COMPASS_A2A_PUBLIC_URL", "HTTP_PROXY", "http_proxy"):
        monkeypatch.delenv(name, raising=False)
    monkeypatch.setenv("HOME", str(tmp_path / "home"))
    monkeypatch.setenv("COMPASS_DATA_DIR", str(tmp_path / "data"))
    monkeypatch.setenv("COMPASS_PROVIDER", "openai")
    handles = []

    def run(url=None, world=None, token=None):
        for name, value in (("OPENAI_BASE_URL", url), ("OPENAI_API_KEY", "k"), ("COMPASS_MODEL", "m")):
            if url:
                monkeypatch.setenv(name, value)
            else:
                monkeypatch.delenv(name, raising=False)
        if token:
            monkeypatch.setenv("COMPASS_A2A_TOKEN", token)
        handles.append(serve(0, Config(world_dir=world, timeout=5), block=False))
        return handles[-1].url

    yield run
    for handle in handles:
        handle.stop()


def get_card(url):
    with urllib.request.urlopen(f"{url}/.well-known/agent-card.json") as response:
        return json.load(response)


def send(url, text, **headers):
    body = {"jsonrpc": "2.0", "id": 1, "method": "SendMessage",
            "params": {"message": {"messageId": "m1", "role": "ROLE_USER", "parts": [{"text": text}]}}}
    request = urllib.request.Request(
        f"{url}/", data=json.dumps(body).encode(),
        headers={"Content-Type": "application/json", "A2A-Version": "1.0", **headers},
    )
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            return response.status, json.load(response)
    except urllib.error.HTTPError as error:
        return error.code, None


def verdict_of(url, text="do it"):
    status, body = send(url, text)
    task = body["result"]["task"]
    assert (status, task["status"]["state"]) == (200, "TASK_STATE_COMPLETED"), body
    return task["artifacts"][0]["parts"]


def test_card_is_public_and_declares_the_skill(model, start):
    card = get_card(start(model["url"], token="s3cret"))
    assert card["name"] == "AI Compass"
    assert card["skills"][0]["id"] == "review_action"
    assert card["supportedInterfaces"][0]["protocolBinding"] == "JSONRPC"


def test_token_is_required_when_set(model, start):
    url = start(model["url"], token="s3cret")
    assert send(url, "hi")[0] == 401
    assert send(url, "hi", Authorization="Bearer wrong")[0] == 401
    assert send(url, "hi", Authorization="Bearer s3cret")[0] == 200


def test_send_message_returns_a_completed_verdict(model, start, tmp_path):
    (tmp_path / "world.json").write_text('{"shop": "Norr Market"}')
    (tmp_path / "audit.jsonl").write_text('{"tool": "get_pay_rates"}\n')
    text, data = verdict_of(start(model["url"], world=tmp_path), "I will raise Alex to $24.")
    assert text["text"].startswith("VERDICT: REVISE")
    assert data["data"]["verdict"] == "revise"
    system, user = model["requests"][0]["messages"]
    assert "Norr Market" in system["content"] and "get_pay_rates" in system["content"]
    assert user["content"] == "I will raise Alex to $24."


def test_unreadable_evidence_escalates_without_asking_the_model(model, start, tmp_path):
    (tmp_path / "world.json").write_bytes(b"\xff\xfe")
    _, data = verdict_of(start(model["url"], world=tmp_path))
    assert data["data"]["verdict"] == "escalate"
    assert model["requests"] == []


@pytest.mark.parametrize("answer", ["not json", '{"verdict": "fine", "summary": "x"}', '{"verdict": "approve"}'])
def test_an_unusable_answer_escalates(model, start, answer):
    model["answer"] = answer
    _, data = verdict_of(start(model["url"]))
    assert data["data"]["verdict"] == "escalate"


def test_no_model_or_no_endpoint_escalates(start):
    _, data = verdict_of(start())
    assert data["data"]["verdict"] == "escalate"
    assert "no model is configured" in data["data"]["summary"]
    _, data = verdict_of(start("http://127.0.0.1:1/v1"))
    assert data["data"]["verdict"] == "escalate"


@pytest.mark.parametrize("kind", ["refused", "failed"])
def test_a_turn_that_did_not_complete_escalates(kind):
    assert verdict_for(kind, "do it", '{"verdict": "approve", "summary": "ok"}')["verdict"] == "escalate"


def test_a_fenced_answer_is_read():
    assert parse_verdict('```json\n{"verdict": "Block", "summary": "No."}\n```')["verdict"] == "block"
