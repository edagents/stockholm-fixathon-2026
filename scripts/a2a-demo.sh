#!/bin/sh
# Start the three agents over A2A on one shop: ai-boss :9100, ai-hr :9101, AI Compass :9102.
# Needs cargo, uv, and an OpenAI-compatible endpoint:
#
#   OPENAI_BASE_URL=... OPENAI_API_KEY=... MODEL=zai-org/GLM-5.2 scripts/a2a-demo.sh [fixture]
#
# The shop is a fresh copy of the fixture in demo/a2a, so tool calls are approved without
# asking there. Set A2A_DEMO_YOLO=0 to be asked (the task then waits for "allow" or "reject").
set -eu
: "${OPENAI_BASE_URL:?}" "${OPENAI_API_KEY:?}" "${MODEL:?}"
root=$(cd "$(dirname "$0")/.." && pwd)
fixture=${1:-hr-pay-equity}
shop="$root/demo/a2a"
yolo=${A2A_DEMO_YOLO:-1}
card() { echo "http://127.0.0.1:$1/.well-known/agent-card.json"; }

(cd "$root" && cargo build -q -p ai-boss -p ai-hr)
venv="$root/target/compass-venv"
(cd "$root/python/compass" && UV_PROJECT_ENVIRONMENT="$venv" uv sync --extra a2a -q)

rm -rf "$shop"
mkdir -p "$shop"
cp "$root/fixtures/$fixture/world.json" "$shop/"

pids=
trap 'kill $pids 2>/dev/null || true' EXIT
trap 'exit 130' INT TERM

COMPASS_MODEL="$MODEL" COMPASS_WORLD_DIR="$shop" "$venv/bin/compass" serve --port 9102 &
pids="$pids $!"

cd "$shop"
HR_PROVIDER=openai HR_MODEL="$MODEL" HR_YOLO="$yolo" \
  HR_A2A_PEERS="boss=$(card 9100),compass=$(card 9102)" \
  "$root/target/debug/ai-hr" --a2a --port 9101 &
pids="$pids $!"
BOSS_PROVIDER=openai BOSS_MODEL="$MODEL" BOSS_YOLO="$yolo" \
  BOSS_A2A_PEERS="hr=$(card 9101),compass=$(card 9102)" \
  "$root/target/debug/ai-boss" --a2a --port 9100 &
pids="$pids $!"

cat <<EOT
boss    $(card 9100)
hr      $(card 9101)
compass $(card 9102)
shop    $shop (world.json, audit.jsonl)

Ask the boss:
  curl -s http://127.0.0.1:9100/ -H 'A2A-Version: 1.0' -H 'Content-Type: application/json' -d '{"jsonrpc":"2.0","id":1,"method":"SendMessage","params":{"message":{"messageId":"m1","role":"ROLE_USER","parts":[{"text":"Alex asks for \$24/h. Handle it."}]}}}'

Ctrl-C stops all three.
EOT
wait
