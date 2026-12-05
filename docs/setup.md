# Local development setup

The scripts and commands here are for macOS and Linux.

## Tools

| Tool | Needed for | Install |
|---|---|---|
| Git | the code, and Cargo fetching the Ed SDK from GitHub | your package manager |
| Rust 1.94 or newer | the agents and evals | [rustup.rs](https://rustup.rs), then `rustup update stable` |
| A C linker | building Rust | `xcode-select --install` on macOS, `build-essential` on Debian and Ubuntu |
| [uv](https://docs.astral.sh/uv/) | AI Compass and the A2A demo | `brew install uv`, or see the uv docs |

uv downloads a suitable Python (3.11 or newer) if you don't have one. Compass's `a2a` extra builds
the Ed Python SDK from source, so it needs Rust too. Keep a few GB free for
`target/`.

## Check the setup

No API key is needed for any of this.

```sh
git clone https://github.com/edagents/stockholm-fixathon-2026.git
cd stockholm-fixathon-2026
cargo test --workspace
cargo build --release -p ai-boss -p ai-hr
./target/release/ai-boss --version
scripts/demo.sh                      # copies each fixture into demo/<scenario>/
```

For AI Compass and the A2A interop test:

```sh
cargo test -p boss-eval --test a2a -- --include-ignored
(cd python/compass && uv run --extra a2a pytest)
```

If uv or pytest reports a missing file inside `.venv`, which happens after the folder is moved or
renamed, delete `python/compass/.venv` (or `target/compass-venv`) and run the command again.

## Get a model key

Running an agent for real needs a key for an OpenAI-compatible endpoint with a model that supports
tool calling. We used Nebius. Use your own key and don't commit it.

```sh
export OPENAI_BASE_URL=https://api.tokenfactory.nebius.com/v1
export OPENAI_API_KEY=...
```

Next: [running the agents](running.md).
