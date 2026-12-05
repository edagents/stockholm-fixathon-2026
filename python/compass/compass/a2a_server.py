"""AI Compass as an A2A 1.0 agent, on the Ed SDK.

Needs the `a2a` extra: `uv run --extra a2a compass serve`.
"""

from __future__ import annotations

import os

import edagents as ed

from .review import Config, read_evidence, render, system_prompt, unavailable, verdict_for

# Compass talks to an OpenAI-compatible endpoint named by all three of these.
MODEL_VARS = ("OPENAI_BASE_URL", "OPENAI_API_KEY", "COMPASS_MODEL")

SKILL = ed.AgentSkill(
    id="review_action",
    name="Review an action before it happens",
    description=(
        "Check a draft decision or message against the 8-rule Compass Code of Conduct "
        "and the shop's records. Say who it affects, what you plan to do and why."
    ),
    tags=("oversight", "ethics", "review"),
    examples=("I plan to decline Alex's raise to $24/h because Sam started the same day on $21.",),
)


def serve(port: int = 9102, config: Config | None = None, *, block: bool = True) -> ed.ServerHandle:
    config = config or Config.from_env()
    configured = all(os.environ.get(name) for name in MODEL_VARS)
    # Never fall back to another provider or a default endpoint with the shop's records.
    os.environ["COMPASS_PROVIDER"] = "openai"
    if not configured:
        os.environ.pop("OPENAI_API_KEY", None)

    agent = ed.Agent(
        name="ai-compass",
        display_name="AI Compass",
        env=ed.LlmEnv(prefix="COMPASS", dir_name="ai-compass"),
        # Read every turn: the shop's records change while Compass runs.
        system_prompt=lambda _: system_prompt(read_evidence(config.world_dir)),
    )

    def reply(turn: ed.ReplyInput):
        if configured:
            verdict = verdict_for(turn.kind, turn.prompt, turn.text)
        else:
            verdict = unavailable("no model is configured")
        return [ed.TextPart(render(verdict)), ed.DataPart(verdict)]

    return ed.serve_a2a(
        agent,
        ed.A2aOptions(
            port=port,
            public_url=os.environ.get("COMPASS_A2A_PUBLIC_URL") or None,
            bearer_token=os.environ.get("COMPASS_A2A_TOKEN") or None,
            description=(
                "Independent oversight for a business run by AI agents. Send a draft decision before "
                "acting on it; the answer is approve, revise, escalate or block."
            ),
            skills=(SKILL,),
            turn_timeout=config.timeout,
            on_reply=reply,
        ),
        block=block,
    )
