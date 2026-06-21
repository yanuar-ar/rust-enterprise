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

if [ -f .env ]; then
  set -a
  . ./.env
  set +a
fi

export RATE_LIMIT_MAX_REQUESTS="${RATE_LIMIT_MAX_REQUESTS:-100000000}"
export SERVER_HOST="${SERVER_HOST:-127.0.0.1}"
export SERVER_PORT="${SERVER_PORT:-8080}"
export SQLX_OFFLINE="${SQLX_OFFLINE:-true}"
export RUST_LOG="${RUST_LOG:-warn}"

echo "Building release..."
cargo build --release --quiet

echo "Serving on ${SERVER_HOST}:${SERVER_PORT} (rate limit raised for load testing)."
echo "Leave this running; start the test in another terminal: ./tests/load/load-test.sh"
exec ./target/release/rust-enterprise
