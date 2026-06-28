#!/usr/bin/env bash
# Run the k6 full-flow load test against an already-running API, then render the
# Step Breakdown table.
#
# Two-terminal flow (recommended — gives the server normal QoS so results are
# accurate; co-locating the generator with the server on macOS starves the
# server onto efficiency cores and collapses throughput):
#   Terminal A:  ./tests/load/serve.sh
#   Terminal B:  ./tests/load/load-test.sh            # standard: 100 TPS for 60s
#                RPS=80 DURATION=60s ./tests/load/load-test.sh
#                FLOW=throughput RPS=100 ./tests/load/load-test.sh   # auth-reuse reads
#
# FLOW=full (default): register+login+profile+list every iteration (CPU-bound,
#   ~80 TPS ceiling with production argon2). FLOW=throughput: auth once then
#   authenticated reads — 100 TPS @ 100% with production argon2.
#
# Requires: k6, bun, and the API running (see serve.sh). Postgres+Redis up.
set -euo pipefail

cd "$(dirname "$0")/../.."

export BASE_URL="${BASE_URL:-http://127.0.0.1:8080}"
export RPS="${RPS:-100}"
export DURATION="${DURATION:-60s}"

if ! curl -sf "${BASE_URL}/api/v1/health" >/dev/null 2>&1; then
  echo "✖ API not reachable at ${BASE_URL}/api/v1/health" >&2
  echo "  Start it in another terminal first:" >&2
  echo "    ./tests/load/serve.sh" >&2
  exit 1
fi

bun run tests/load/run.ts
