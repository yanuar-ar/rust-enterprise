#!/usr/bin/env bash
# Start the API in the FOREGROUND for load testing — release build, rate limit
# effectively disabled. Run this in its own terminal so the server gets normal
# scheduling/QoS (a server backgrounded inside the load script gets demoted to
# efficiency cores on macOS and collapses under load).
#
# Terminal A:  ./tests/load/serve.sh
# Terminal B:  ./tests/load/load-test.sh
set -euo pipefail

cd "$(dirname "$0")/../.."

# Capture any ARGON2_* overrides from the caller so they win over .env
# (lets you load test a lighter profile without editing .env), e.g.:
#   ARGON2_MEMORY_KIB=4096 ARGON2_ITERATIONS=1 ./tests/load/serve.sh
_a_mem="${ARGON2_MEMORY_KIB:-}"
_a_iter="${ARGON2_ITERATIONS:-}"
_a_par="${ARGON2_PARALLELISM:-}"

if [ -f .env ]; then
  set -a
  . ./.env
  set +a
fi

[ -n "${_a_mem}" ] && export ARGON2_MEMORY_KIB="${_a_mem}"
[ -n "${_a_iter}" ] && export ARGON2_ITERATIONS="${_a_iter}"
[ -n "${_a_par}" ] && export ARGON2_PARALLELISM="${_a_par}"

export RATE_LIMIT_MAX_REQUESTS="${RATE_LIMIT_MAX_REQUESTS:-100000000}"
export SERVER_HOST="${SERVER_HOST:-127.0.0.1}"
export SERVER_PORT="${SERVER_PORT:-8080}"
export SQLX_OFFLINE="${SQLX_OFFLINE:-true}"
export RUST_LOG="${RUST_LOG:-warn}"

# Restart Docker (postgres + redis) before every load-test session for a clean
# baseline (frees accumulated container CPU/memory). Set SKIP_DOCKER_RESTART=1 to skip.
if [ "${SKIP_DOCKER_RESTART:-0}" != "1" ]; then
  echo "Restarting Docker (postgres + redis)..."
  docker compose restart
  echo "Waiting for postgres + redis..."
  for _ in $(seq 1 60); do
    if docker exec rust-enterprise-postgres pg_isready -U app -d app >/dev/null 2>&1 \
      && docker exec rust-enterprise-redis redis-cli ping >/dev/null 2>&1; then
      break
    fi
    sleep 0.5
  done
fi

echo "Building release..."
cargo build --release --quiet

echo "Serving on ${SERVER_HOST}:${SERVER_PORT} (rate limit raised for load testing)."
echo "Leave this running; start the test in another terminal: ./tests/load/load-test.sh"
exec ./target/release/rust-enterprise
