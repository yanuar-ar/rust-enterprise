// Bun orchestrator — preflight, run k6, then render the Step Breakdown table.
//
// Usage: bun run tests/load/run.ts
// Env:   BASE_URL (default http://127.0.0.1:8080), RPS (100), DURATION (60s)
//
// Assumes the API is already running. For a fully self-contained run that also
// boots the API with a raised rate limit, use ./tests/load/load-test.sh.

import { mkdirSync } from "fs";
import { resolve } from "path";
import { renderReport } from "./report.ts";

const ROOT = resolve(import.meta.dir, "../..");
const BASE_URL = process.env.BASE_URL || "http://127.0.0.1:8080";
const RPS = process.env.RPS || "100";
const DURATION = process.env.DURATION || "60s";

const health = await fetch(`${BASE_URL}/health`).catch(() => null);
if (!health || !health.ok) {
  console.error(`✖ API not reachable at ${BASE_URL}/health`);
  console.error("  Start it first (with a high rate limit so the limiter doesn't skew results):");
  console.error("    RATE_LIMIT_MAX_REQUESTS=100000000 cargo run");
  console.error("  …or run the all-in-one wrapper: ./tests/load/load-test.sh");
  process.exit(1);
}
console.log(`✔ API reachable at ${BASE_URL}`);
console.log(`▶ k6: RPS=${RPS} DURATION=${DURATION}\n`);

mkdirSync(resolve(ROOT, "tests/load/results"), { recursive: true });

const proc = Bun.spawn(["k6", "run", "tests/load/k6/full-flow.js"], {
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
