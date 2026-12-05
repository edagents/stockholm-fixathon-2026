# Agent to agent (A2A)

`ai-boss` and `ai-hr` can run as A2A servers and message each other, or any other A2A agent:

```sh
ai-hr --a2a --port 9101        # card at http://127.0.0.1:9101/.well-known/agent-card.json
BOSS_A2A_PEERS="hr=http://127.0.0.1:9101/.well-known/agent-card.json,compass=<card url>" ai-boss --a2a --port 9100
```

Each peer becomes an `a2a_send_message` target for the model. Sending is a mutating tool, and a
tool that needs approval holds the task in `TASK_STATE_INPUT_REQUIRED` until the caller answers.
`BOSS_GUARD` and `HR_GUARD` apply to A2A turns exactly as they do over ACP. `crates/boss-eval/tests/a2a.rs`
covers boss asking HR.

## The third agent: AI Compass

[`python/compass`](../python/compass) serves AI Compass over A2A. Boss and HR send it a draft before a decision that
seriously affects a person, and it answers approve, revise, escalate or block. When a peer is
named `compass`, their prompt says so. Nothing enforces it yet: it is a prompt rule, not a guard.

```sh
OPENAI_BASE_URL=... OPENAI_API_KEY=... MODEL=... scripts/a2a-demo.sh   # all three on one shop
cargo test -p boss-eval --test a2a -- --include-ignored                # needs uv, no API key
```
