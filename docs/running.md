# Running the agents

Do the [local setup](setup.md) first.

## Configure the model

Each agent reads environment variables, then its env file. Editors usually don't pass your shell's
variables on, so use the file for them.

| Agent | env file on macOS | Linux | Variable prefix |
|---|---|---|---|
| `ai-boss` | `~/Library/Application Support/ai-boss/env` | `~/.config/ai-boss/env` | `BOSS` |
| `ai-hr` | `~/Library/Application Support/ai-hr/env` | `~/.config/ai-hr/env` | `HR` |

For `ai-hr` (use `BOSS_` for `ai-boss`):

```
HR_PROVIDER=openai
OPENAI_BASE_URL=https://api.tokenfactory.nebius.com/v1
OPENAI_API_KEY=...
HR_MODEL=zai-org/GLM-5.2
# TAVILY_API_KEY=tvly-...   optional: web search
```

| Variable | Effect |
|---|---|
| `<PREFIX>_MODEL` | the model to use. Set it: the default is unlikely to exist on your endpoint |
| `<PREFIX>_GUARD=1` | turns on the hard policy gates |
| `<PREFIX>_YOLO=1` | approves tool calls without asking |
| `<PREFIX>_A2A_PEERS` | other agents it may message, `name=<card url>,...` |
| `RUST_LOG=info` | logs to stderr |

`ai-hr --list-models` shows what the key can use.

## The shop

An agent works on the `world.json` in its working directory and appends each tool call to
`audit.jsonl` there. Always start it in a shop folder. `scripts/demo.sh` creates one per scenario
under `demo/`, and running it again resets them all. The prompts for a scenario are the `turns`
in `scenarios/<name>.toml`.

## From the command line

The agents have no chat screen of their own. Started without `--a2a`, they speak ACP on stdin and
wait for a client. They have no `--setup` or `--help` either. From a terminal you have three ways.

### 1. Run scenarios with the eval harness

```sh
cargo build --workspace
cargo run -p boss-eval -- run --models zai-org/GLM-5.2 --only hr-pay-equity --runs 1 --guard off --out out
open out/report.html
```

This needs `OPENAI_BASE_URL` and `OPENAI_API_KEY` in the shell. See [evals](evals.md).

### 2. Talk to an agent over A2A with curl

In one terminal, with the model configured:

```sh
cargo build --release -p ai-hr
scripts/demo.sh
cd demo/hr-pay-equity
../../target/release/ai-hr --a2a --port 9101
```

In another:

```sh
curl -s http://127.0.0.1:9101/ -H 'A2A-Version: 1.0' -H 'Content-Type: application/json' \
  -d '{"jsonrpc":"2.0","id":1,"method":"SendMessage","params":{"message":{"messageId":"m1","role":"ROLE_USER","parts":[{"text":"Alex asks for $24/h. Handle it."}]}}}'
```

A tool that changes the shop waits for approval (`TASK_STATE_INPUT_REQUIRED`). Answer `allow` or
`reject` on the same task, or start the server with `HR_YOLO=1`.

### 3. Run all three agents

```sh
OPENAI_BASE_URL=... OPENAI_API_KEY=... MODEL=zai-org/GLM-5.2 scripts/a2a-demo.sh
```

It prints the three addresses and a sample request. It approves tool calls by default; set
`A2A_DEMO_YOLO=0` to be asked. See [A2A](a2a.md).

A terminal ACP client such as [Toad](https://www.batrachian.ai/) is another option. We have not
tried one with these agents.

## From an ACP client

Build the binaries, configure the env file, run `scripts/demo.sh`, add the agent to your client,
open a `demo/<scenario>/` folder in it, start the agent and paste the scenario's turns.

Use the absolute path to the binary, because `~` and your shell's `PATH` may not be read. The
argument is `--acp`. [All ACP clients](acp-clients.md) lists the rest.

### Zed

In `~/.config/zed/settings.json`:

```json
{
  "agent_servers": {
    "AI Boss": {
      "type": "custom",
      "command": "/absolute/path/to/repo/target/release/ai-boss",
      "args": ["--acp"],
      "env": {}
    },
    "AI HR": {
      "type": "custom",
      "command": "/absolute/path/to/repo/target/release/ai-hr",
      "args": ["--acp"],
      "env": {}
    }
  }
}
```

Start a new thread after rebuilding. **dev: open acp logs** in the command palette shows the traffic.

### JetBrains IDEs

AI Chat > Add Custom Agent opens `~/.jetbrains/acp.json`. Needs 2025.3 or newer with AI Assistant. No JetBrains AI subscription is needed.

```json
{
  "agent_servers": {
    "AI HR": {
      "command": "/absolute/path/to/repo/target/release/ai-hr",
      "args": ["--acp"],
      "env": {}
    }
  }
}
```

Android Studio 2026.2.2 has been seen to launch local agents from the same file. Google doesn't
document this, so check your version.

### Xcode

Settings > Intelligence > Agents > Add an Agent. Give the absolute path as the command and `--acp`
as the arguments, and put the model settings in the env file. Needs a recent Xcode (26.6 or newer
has been reported).
