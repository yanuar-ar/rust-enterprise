#!/usr/bin/env bash
# All-in-one load test: boot the API (with a raised rate limit), run the k6
# full-flow test via Bun, render the Step Breakdown table, then tear down.
#
# Usage:
#   ./tests/load/load-test.sh                 # standard test: RPS=100, DURATION=60s
#   RPS=10 DURATION=30s ./tests/load/load-test.sh   # override
#
# Requires: cargo, k6, bun, and Postgres+Redis up (docker compose up -d).
set -euo pipefail

# Move to the project root (two levels up from this script).
cd "$(dirname "$0")/../.."

# Load .env (DATABASE_URL, REDIS_URL, JWT_SECRET, ...).
if [ -f .env ]; then
  set -a
  . ./.env
  set +a
fi

# Raise the rate limit so the limiter doesn't skew load-test numbers.
export RATE_LIMIT_MAX_REQUESTS="${RATE_LIMIT_MAX_REQUESTS:-100000000}"
export SERVER_PORT="${SERVER_PORT:-8080}"
export SQLX_OFFLINE="${SQLX_OFFLINE:-true}"
BASE_URL="${BASE_URL:-http://127.0.0.1:${SERVER_PORT}}"
export BASE_URL
export RPS="${RPS:-100}"
export DURATION="${DURATION:-60s}"

echo "Building API..."
cargo build --quiet

echo "Starting API on ${BASE_URL} (RATE_LIMIT_MAX_REQUESTS=${RATE_LIMIT_MAX_REQUESTS})..."
./target/debug/rust-enterprise >/tmp/load-server.log 2>&1 &
SERVER_PID=$!
cleanup() { kill "${SERVER_PID}" 2>/dev/null || true; }
trap cleanup EXIT

# Wait for readiness.
for _ in $(seq 1 40); do
  if curl -sf "${BASE_URL}/health" >/dev/null 2>&1; then
    break
  fi
  sleep 0.5
done
if ! curl -sf "${BASE_URL}/health" >/dev/null 2>&1; then
  echo "✖ API failed to start; see /tmp/load-server.log" >&2
  tail -20 /tmp/load-server.log >&2 || true
  exit 1
fi

echo "Running load test (RPS=${RPS} DURATION=${DURATION})..."
bun run tests/load/run.ts
