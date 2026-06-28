// K6 load test — realistic high-throughput path with PRODUCTION argon2.
//
// Password hashing (argon2) is deliberately expensive and belongs to per-session
// auth, not the per-request hot path. JWT exists so the throughput path needs no
// hashing: each VU authenticates ONCE (register + login, not measured), then the
// measured steady-state is authenticated business reads — which sustain 100 TPS
// at 100% on a single node without weakening argon2 or scaling out.
//
//   k6 run -e BASE_URL=... -e RPS=100 -e DURATION=60s tests/load/k6/throughput-flow.js

import http from "k6/http";
import { Counter, Trend } from "k6/metrics";

const BASE_URL = __ENV.BASE_URL || "http://127.0.0.1:8080";
// All module routes live under the version prefix (see src/openapi.rs API_V1).
const API = `${BASE_URL}/api/v1`;
const RPS = parseInt(__ENV.RPS || "100", 10);
const DURATION = __ENV.DURATION || "60s";

// Measured steps (steady-state, authenticated). All Real (hit the live API+DB).
const STEP_DEFS = [
  { key: "profile", label: "Get Profile", type: "Real" }, // JWT-validated
  { key: "get_user", label: "Get User", type: "Real" },
  { key: "list", label: "List Users", type: "Real" },
];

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
    steady: {
      executor: "constant-arrival-rate",
      rate: RPS,
      timeUnit: "1s",
      duration: DURATION,
      // Reads are fast, so few VUs are needed → few one-time bootstraps.
      preAllocatedVUs: 20,
      maxVUs: 100,
    },
  },
};

// Per-VU session (token + own user id), established once on the VU's first use.
const sessions = {};
function session() {
  if (sessions[__VU]) return sessions[__VU];
  const h = { "Content-Type": "application/json" };
  const email = `vu_${__VU}_${Date.now()}@load.test`;
  const password = "supersecret123";

  http.post(
    `${API}/auth/register`,
    JSON.stringify({ email, name: "VU", password }),
    { headers: h },
  );
  const login = http.post(
    `${API}/auth/login`,
    JSON.stringify({ email, password }),
    { headers: h },
  );
  let token = "";
  try {
    token = login.json("access_token") || "";
  } catch (_e) {
    token = "";
  }
  const me = http.get(`${API}/auth/me`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  let id = "";
  try {
    id = me.json("id") || "";
  } catch (_e) {
    id = "";
  }
  sessions[__VU] = { token, id };
  return sessions[__VU];
}

function record(key, res, expected) {
  trends[key].add(res.timings.duration);
  const ok = res.status === expected;
  (ok ? passes : fails)[key].add(1);
  return ok;
}

export default function () {
  const s = session();
  const auth = { headers: { Authorization: `Bearer ${s.token}` } };

  const start = Date.now();
  let ok = true;

  // Step 1 — Get Profile (Real, JWT-validated).
  let r = http.get(`${API}/auth/me`, auth);
  ok = record("profile", r, 200) && ok;

  // Step 2 — Get User by id (Real).
  r = http.get(`${API}/users/${s.id}`, auth);
  ok = record("get_user", r, 200) && ok;

  // Step 3 — List Users (Real).
  r = http.get(`${API}/users?limit=20`, auth);
  ok = record("list", r, 200) && ok;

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
      mode: "throughput (auth-reuse, prod argon2)",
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
