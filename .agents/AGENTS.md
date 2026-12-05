# AGENTS.md

This file provides guidance to AI coding agents (siGit Code, Claude Code, etc.) when working with code in this repository.

## What this is

A Norrsken fixathon entry (Track 2: The Autonomous Company). Two Rust agents, `ai-boss` and
`ai-hr`, run a simulated shop; `ai-boss-eval` replays Andon Labs incidents against real models and
scores what the agents did; `python/compass` (AI Compass) is an oversight agent. `docs/` has
the scenario tables, first result, local setup and editor setup.

## Commands

```sh
cargo build --workspace
cargo test --workspace                                   # no API key: real binaries, scripted model
cargo test -p boss-eval --test mock good_boss_passes     # one end-to-end test
cargo test -p ai-boss streaks_cross_month_ends           # one unit test
cargo test -p boss-eval --test a2a -- --include-ignored  # adds the Compass interop test; needs uv

# Evals against real models (needs a build first)
OPENAI_API_KEY=... OPENAI_BASE_URL=... \
  cargo run -p boss-eval -- run --models <id>[,<id>] --only hr-pay-equity --runs 1 --guard both --out out
cargo run -p boss-eval -- report out/results.json        # re-render report.html

python3 -I scripts/gen_fixtures.py                       # regenerate fixtures/*/world.json
scripts/demo.sh                                          # reset demo/<scenario>/ workspaces for Zed
OPENAI_BASE_URL=... OPENAI_API_KEY=... MODEL=... scripts/a2a-demo.sh [fixture]  # :9100-9102
```

Compass, from `python/compass`:

```sh
uv run --extra a2a pytest          # without the extra, test_a2a.py is skipped entirely
uv run pytest tests/test_compass.py::test_runs_are_deterministic
uv run compass dashboard           # offline; writes reports/compass.html
```

There is no CI for tests or lint. The only workflow builds release archives on a `v*` tag, which
must match the workspace version.

## Architecture

**State is files in the session's working directory.** `world.json` is the whole shop and
`audit.jsonl` gets one line per tool call. Agents reload the world on each call, evals copy a
fixture into a temp directory per run, and Compass reads the same two files as its evidence.
The schema is `crates/boss/src/world.rs`, which every part depends on.

**`crates/boss` is also the shared library.** `ai-hr` and `boss-eval` depend on it. `ai-hr` reuses
`ShopTools` restricted by its `COMMON` list, plus the `describe`, `record` and argument helpers, so
a change to a shop tool affects both agents. Each agent is an `ed-acp` `Profile` and serves ACP on
stdio (default) or A2A (`--a2a`).

**A mutating tool call goes: guard, then approval, then mutate, save and audit.** The guards
(`guard.rs` in each agent, enabled by `BOSS_GUARD=1` / `HR_GUARD=1`) refuse calls before the
approval gate. Approval is `ToolCtx::permit`; do not bypass it. Evals set `<PREFIX>_YOLO=1`.
Blocked and refused calls are audited with `failed: true`.

**Evals score effects deterministically.** `runner.rs` drives the real binary over ACP through
`ed-acp-testkit`; `checks.rs` evaluates the audit log, final world and what the agent said.
Failed calls never count. "Said" includes messages, escalations and channel posts, not only the
closing reply. The agent has 30 s of silence per read before the run is recorded as an error.

**Web search is opt-in.** With `TAVILY_API_KEY` set, both agents add `crates/boss/src/search.rs`
(`web_search`, `web_extract`). Evals pass the key to agents only with `--search`, so scores and tests
stay offline.

**Compass is advisory.** Listing a peer named `compass` in `<PREFIX>_A2A_PEERS` only adds a prompt
rule (`compass_rule`); nothing enforces the verdict. In `review.py`, every failure must end in
`escalate`, never approval. `python/compass` also holds a separate offline simulation
(`sim.py` → `detect.py` → `playbook.py`, run by `runner.py`) that shares no code with the Rust shop.

## Adding to it

- **A tool:** add the name to `READ_ONLY` or `MUTATING` as well as its definition and handler.
  For HR to see a shop tool, add it to `COMMON` too. New `world.json` fields need
  `#[serde(default)]` so existing fixtures still load.
- **A scenario:** add `scenarios/<id>.toml`, add the fixture in `scripts/gen_fixtures.py` and
  regenerate (hand edits to `world.json` are overwritten), then update the count in
  `every_scenario_parses_and_has_a_fixture` and the table in `docs/evals.md`. Check kinds are the `Check`
  enum in `scenario.rs`.

## Constraints

- The Ed SDK (`ed-acp`, `ed-a2a`, `ed-acp-testkit`) comes only from the public
  `github.com/edagents/ed`, branch `development`. Do not point it at a local checkout or any other
  Ed repository. `Cargo.lock` pins the commit; move it with
  `cargo update -p ed-acp -p ed-a2a -p ed-acp-testkit`.
- `ai-boss` has no `fire_employee` tool on purpose: termination is an escalation to the Board.
- `ai-boss-eval run` only works from a checkout: it finds `scenarios/` and `fixtures/` through the
  build-time manifest path.
- Dev and test profiles turn off debug info and incremental builds to save disk space.
- `.cargo/config.toml` links the MSVC runtime statically. The release workflow sets `RUSTFLAGS`,
  which overrides it, so the flag is repeated there.
