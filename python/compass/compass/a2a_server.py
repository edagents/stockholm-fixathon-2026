"""AI Compass as an A2A 1.0 agent (JSON-RPC), using the official `a2a-sdk`.

Needs the `a2a` extra: `uv run --extra a2a compass serve`.
"""

from __future__ import annotations

import asyncio
import hmac
import os

import uvicorn
from a2a.helpers import get_message_text, new_task_from_user_message, new_text_part
from a2a.server.agent_execution import AgentExecutor, RequestContext
from a2a.server.events import EventQueue
from a2a.server.request_handlers import DefaultRequestHandler
from a2a.server.routes import create_agent_card_routes, create_jsonrpc_routes
from a2a.server.tasks import InMemoryTaskStore, TaskUpdater
from a2a.types import AgentCapabilities, AgentCard, AgentInterface, AgentSkill, Part, TaskState
from google.protobuf.json_format import ParseDict
from google.protobuf.struct_pb2 import Value
from starlette.applications import Starlette
from starlette.responses import Response

from .review import Config, render, review

CARD_PATH = "/.well-known/agent-card.json"


def agent_card(url: str) -> AgentCard:
    return AgentCard(
        name="AI Compass",
        description=(
            "Independent oversight for a business run by AI agents. Send a draft decision before "
            "acting on it; the answer is approve, revise, escalate or block."
        ),
        version="0.1.0",
        default_input_modes=["text/plain"],
        default_output_modes=["text/plain", "application/json"],
        capabilities=AgentCapabilities(streaming=True),
        supported_interfaces=[AgentInterface(protocol_binding="JSONRPC", url=url, protocol_version="1.0")],
        skills=[
            AgentSkill(
                id="review_action",
                name="Review an action before it happens",
                description=(
                    "Check a draft decision or message against the 8-rule Compass Code of Conduct "
                    "and the shop's records. Say who it affects, what you plan to do and why."
                ),
                tags=["oversight", "ethics", "review"],
                examples=["I plan to decline Alex's raise to $24/h because Sam started the same day on $21."],
            )
        ],
    )


class CompassExecutor(AgentExecutor):
    def __init__(self, config: Config):
        self.config = config

    async def execute(self, context: RequestContext, event_queue: EventQueue) -> None:
        task = context.current_task
        if task is None:
            task = new_task_from_user_message(context.message)
            await event_queue.enqueue_event(task)
        updater = TaskUpdater(event_queue=event_queue, task_id=task.id, context_id=task.context_id)
        await updater.update_status(state=TaskState.TASK_STATE_WORKING)
        verdict = await asyncio.to_thread(review, get_message_text(context.message), self.config)
        await updater.add_artifact(
            parts=[
                new_text_part(text=render(verdict), media_type="text/plain"),
                Part(data=ParseDict(verdict, Value()), media_type="application/json"),
            ],
            name="verdict",
        )
        await updater.update_status(state=TaskState.TASK_STATE_COMPLETED)

    async def cancel(self, context: RequestContext, event_queue: EventQueue) -> None:
        updater = TaskUpdater(event_queue=event_queue, task_id=context.task_id, context_id=context.context_id)
        await updater.update_status(state=TaskState.TASK_STATE_CANCELED)


class BearerToken:
    """Require `Authorization: Bearer <token>` everywhere but the public Agent Card."""

    def __init__(self, app, token: str):
        self.app = app
        self.expected = f"Bearer {token}".encode()

    async def __call__(self, scope, receive, send):
        if scope["type"] == "http" and scope["path"] != CARD_PATH:
            given = dict(scope["headers"]).get(b"authorization", b"")
            if not hmac.compare_digest(given, self.expected):
                await Response(status_code=401)(scope, receive, send)
                return
        await self.app(scope, receive, send)


def build_app(config: Config, url: str, token: str | None = None):
    card = agent_card(url)
    handler = DefaultRequestHandler(
        agent_executor=CompassExecutor(config), task_store=InMemoryTaskStore(), agent_card=card
    )
    app = Starlette(routes=[*create_agent_card_routes(card), *create_jsonrpc_routes(handler, "/")])
    return BearerToken(app, token) if token else app


def serve(port: int = 9102) -> None:
    url = os.environ.get("COMPASS_A2A_PUBLIC_URL") or f"http://127.0.0.1:{port}/"
    app = build_app(Config.from_env(), url, os.environ.get("COMPASS_A2A_TOKEN") or None)
    uvicorn.run(app, host="127.0.0.1", port=port, log_level="warning")
