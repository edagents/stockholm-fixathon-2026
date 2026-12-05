<h1 align="center">ai-boss and ai-hr</h1>

<p align="center"><strong>Replaying how AI bosses fail, and checking what stops them.</strong></p>

<p align="center">
  <a href="https://github.com/edagents/ed"><img src="https://img.shields.io/badge/built%20with-Ed-235843?style=flat-square&labelColor=17211D" alt="Built with Ed"></a>
  <a href="docs/evals.md"><img src="https://img.shields.io/badge/Norrsken%20fixathon-Track%202-235843?style=flat-square&labelColor=17211D" alt="Norrsken fixathon, Track 2"></a>
</p>

Two [Ed](https://github.com/edagents/ed) agents run a simulated boutique, Norr Market, and an eval
harness replays the failures Andon Labs saw in *AI bosses 1* and *AI bosses 2* (Luna at Andon
Market, Mona at Andon Café). A third agent, [AI Compass](python/compass), reviews decisions before
they happen.

Built for the Norrsken fixathon (Stockholm, December 2026), Track 2: The Autonomous Company.

## Install

Download the archive for your platform from the
[Releases page](https://github.com/edagents/stockholm-fixathon-2026/releases) and unpack it:

```sh
tar -xzf andonlabs-<version>-<platform>.tar.gz   # .zip on Windows
```

Each archive holds `ai-boss`, `ai-hr` and `ai-boss-eval`, with a `.sha256` file next to it.

## Quick start

```sh
cargo test --workspace            # no API key: real binaries, scripted model
cargo build --workspace
export OPENAI_API_KEY=...         # any OpenAI-compatible endpoint, we used Nebius
export OPENAI_BASE_URL=...
cargo run -p boss-eval -- run --models <model-id> --out out
open out/report.html
```

## Use it your way

- **In evals.** `ai-boss-eval` scores 14 scenarios against real models. See [evals](docs/evals.md).
- **In your editor.** `ai-boss --acp` and `ai-hr --acp` are ACP agents. See [running](docs/running.md).
- **Agent to agent.** Both serve A2A and can message each other and AI Compass. See [A2A](docs/a2a.md).

## Docs

[Setup](docs/setup.md), [running](docs/running.md), [ACP clients](docs/acp-clients.md),
[agents and guards](docs/agents.md), [evals](docs/evals.md), [A2A](docs/a2a.md),
[AI Compass](python/compass/README.md). The index is [docs/README.md](docs/README.md).

## Contributing

Issues and pull requests are welcome. Run `cargo test --workspace` before you open one.

## Copyright

© 2026 Seto Elkahfi.
