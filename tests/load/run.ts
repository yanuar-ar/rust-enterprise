// Bun orchestrator — preflight, run k6, then render the Step Breakdown table.
//
// Usage: bun run tests/load/run.ts
// Env:   BASE_URL (default http://127.0.0.1:8080), RPS (100), DURATION (60s)
//
// Assumes the API is already running (start it with ./tests/load/serve.sh in
// another terminal). ./tests/load/load-test.sh wraps this with a preflight check.

import { mkdirSync } from "fs";
import { resolve } from "path";
import { renderReport } from "./report.ts";

const ROOT = resolve(import.meta.dir, "../..");
const BASE_URL = process.env.BASE_URL || "http://127.0.0.1:8080";
const RPS = process.env.RPS || "100";
const DURATION = process.env.DURATION || "60s";

// FLOW=throughput (default): realistic high-throughput path — authenticate once
//   per VU, then drive authenticated reads. Hits 100 TPS @ 100% with production
//   argon2 (no hashing on the hot path).
// FLOW=full: register -> login -> profile -> list every iteration (2 argon2
//   hashes/iter). Exercises the full write+auth path; CPU-bound (~80 TPS ceiling
//   with production argon2).
const FLOW = process.env.FLOW || "throughput";
const SCRIPT =
  FLOW === "full"
    ? "tests/load/k6/full-flow.js"
    : "tests/load/k6/throughput-flow.js";

const health = await fetch(`${BASE_URL}/health`).catch(() => null);
if (!health || !health.ok) {
  console.error(`✖ API not reachable at ${BASE_URL}/health`);
  console.error("  Start it in another terminal first: ./tests/load/serve.sh");
  process.exit(1);
}
console.log(`✔ API reachable at ${BASE_URL}`);
console.log(`▶ k6: FLOW=${FLOW} RPS=${RPS} DURATION=${DURATION}\n`);

mkdirSync(resolve(ROOT, "tests/load/results"), { recursive: true });

const proc = Bun.spawn(["k6", "run", SCRIPT], {
  cwd: ROOT,
  env: { ...process.env, BASE_URL, RPS, DURATION },
  stdout: "inherit",
  stderr: "inherit",
});
const code = await proc.exited;
if (code !== 0) {
  console.error(`\nk6 exited with code ${code}`);
  process.exit(code);
}

console.log("\n" + renderReport(resolve(ROOT, "tests/load/results/summary.json")));
