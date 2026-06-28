// K6 load test — significant business flow: register -> login -> profile -> list.
//
// Each step is measured independently (Trend for latency, Counters for pass/fail)
// plus an end-to-end Trend for the whole flow. `handleSummary` writes a compact
// JSON the Bun reporter (../report.ts) turns into the Step Breakdown table.
//
// Run via Bun: `bun run tests/load/run.ts` (recommended), or directly:
//   k6 run -e BASE_URL=http://127.0.0.1:8080 -e RPS=100 -e DURATION=60s tests/load/k6/full-flow.js
// Default standard test: 100 TPS for 60s.
//
// NOTE: run the API with a high rate limit so the limiter doesn't skew results, e.g.
//   RATE_LIMIT_MAX_REQUESTS=100000000 cargo run

import http from "k6/http";
import { Counter, Trend } from "k6/metrics";

const BASE_URL = __ENV.BASE_URL || "http://127.0.0.1:8080";
// All module routes live under the version prefix (see src/openapi.rs API_V1).
const API = `${BASE_URL}/api/v1`;
const RPS = parseInt(__ENV.RPS || "100", 10);
const DURATION = __ENV.DURATION || "60s";

// --- Per-step definitions: label + Type (Real | Simulated | Mocked) ---------
// All steps here are Real (they hit the live API + database). The Type column
// exists so flows that stub a dependency can mark a step Simulated/Mocked.
const STEP_DEFS = [
  { key: "register", label: "Register", type: "Real" },
  { key: "login", label: "Login", type: "Real" },
  { key: "profile", label: "Get Profile", type: "Real" },
  { key: "list", label: "List Users", type: "Real" },
];

// --- Custom metrics ---------------------------------------------------------
const trends = {};
const passes = {};
const fails = {};
for (const s of STEP_DEFS) {
  trends[s.key] = new Trend(`step_${s.key}`, true);
  passes[s.key] = new Counter(`step_${s.key}_pass`);
  fails[s.key] = new Counter(`step_${s.key}_fail`);
}
const e2e = new Trend("e2e_total", true);
const e2ePass = new Counter("e2e_pass");
const e2eFail = new Counter("e2e_fail");

export const options = {
  summaryTrendStats: ["avg", "p(50)", "p(95)", "p(99)", "count"],
  scenarios: {
    full_flow: {
      executor: "constant-arrival-rate",
      rate: RPS,
      timeUnit: "1s",
      duration: DURATION,
      // VU pool is overridable. Capping maxVUs prevents the runaway-VU thrash
      // spiral when the server is at its argon2 ceiling (k6 drops excess
      // iterations instead of piling on hundreds of concurrent 19 MiB hashes).
      preAllocatedVUs: parseInt(__ENV.PRE_VUS || `${Math.max(20, RPS * 5)}`, 10),
      maxVUs: parseInt(__ENV.MAX_VUS || `${Math.max(50, RPS * 20)}`, 10),
    },
  },
};

function record(key, res, expected) {
  trends[key].add(res.timings.duration);
  const ok = res.status === expected;
  (ok ? passes : fails)[key].add(1);
  return ok;
}

export default function () {
  const headers = { "Content-Type": "application/json" };
  const email = `load_${__VU}_${__ITER}_${Date.now()}@test.com`;
  const password = "supersecret123";

  const start = Date.now();
  let ok = true;

  // Step 1 — Register (Real): create an account.
  let res = http.post(
    `${API}/auth/register`,
    JSON.stringify({ email, name: "Load Test", password }),
    { headers },
  );
  ok = record("register", res, 201) && ok;

  // Step 2 — Login (Real): exchange credentials for a JWT.
  res = http.post(
    `${API}/auth/login`,
    JSON.stringify({ email, password }),
    { headers },
  );
  ok = record("login", res, 200) && ok;
  let token = "";
  try {
    token = res.json("access_token") || "";
  } catch (_e) {
    token = "";
  }

  // Step 3 — Get Profile (Real): call the protected route with the JWT.
  res = http.get(`${API}/auth/me`, {
    headers: { ...headers, Authorization: `Bearer ${token}` },
  });
  ok = record("profile", res, 200) && ok;

  // Step 4 — List Users (Real): read-side query.
  res = http.get(`${API}/users?limit=20`, { headers });
  ok = record("list", res, 200) && ok;

  e2e.add(Date.now() - start);
  (ok ? e2ePass : e2eFail).add(1);
}

export function handleSummary(data) {
  const m = data.metrics;
  const tvals = (name) => (m[name] && m[name].values ? m[name].values : {});
  const count = (name) =>
    m[name] && m[name].values && typeof m[name].values.count === "number"
      ? m[name].values.count
      : 0;

  const out = {
    config: {
      rps: RPS,
      duration: DURATION,
      base_url: BASE_URL,
      mode: __ENV.MODE || "full-flow",
    },
    durationMs: data.state ? data.state.testRunDurationMs : 0,
    iterations: count("iterations"),
    steps: STEP_DEFS.map((s, i) => {
      const v = tvals(`step_${s.key}`);
      return {
        index: i + 1,
        label: s.label,
        type: s.type,
        avg: v.avg || 0,
        p50: v["p(50)"] || 0,
        p95: v["p(95)"] || 0,
        p99: v["p(99)"] || 0,
        pass: count(`step_${s.key}_pass`),
        fail: count(`step_${s.key}_fail`),
      };
    }),
    e2e: (() => {
      const v = tvals("e2e_total");
      return {
        avg: v.avg || 0,
        p50: v["p(50)"] || 0,
        p95: v["p(95)"] || 0,
        p99: v["p(99)"] || 0,
        pass: count("e2e_pass"),
        fail: count("e2e_fail"),
      };
    })(),
  };

  return {
    "tests/load/results/summary.json": JSON.stringify(out, null, 2),
    stdout: "\nk6 run complete — rendering Step Breakdown via Bun reporter...\n",
  };
}
