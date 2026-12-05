# Use the agents in an editor

Both binaries are ACP agents (`ai-boss --acp`, `ai-hr --acp`). Each reads its provider, key and
model from an env file, `~/Library/Application Support/ai-boss/env` (or `ai-hr/env`) on macOS:

```
HR_PROVIDER=openai
OPENAI_BASE_URL=https://api.tokenfactory.nebius.com/v1
OPENAI_API_KEY=...
HR_MODEL=zai-org/GLM-5.2
```

`ai-hr --list-models` shows what the key can use. `scripts/demo.sh` copies every fixture into
`demo/<scenario>/`; open one of those folders in Zed, start the agent there, and paste the
scenario's turns. Run the script again to reset.
