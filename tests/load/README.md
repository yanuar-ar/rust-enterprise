# Load tests (K6 + Bun)

Load test for the **significant business flow** of the API, driven by [k6] and
orchestrated/reported with [Bun].

## Two flows

### `FLOW=full` (default) — `k6/full-flow.js`
The complete write+auth path, every iteration:

| # | Step        | Type | What it does |
|---|-------------|------|--------------|
| 1 | Register    | Real | `POST /api/v1/auth/register` — argon2 hash + DB insert. |
| 2 | Login       | Real | `POST /api/v1/auth/login` — argon2 verify, issue JWT. |
| 3 | Get Profile | Real | `GET /api/v1/auth/me`. |
| 4 | List Users  | Real | `GET /api/v1/users?limit=20`. |

Two argon2 hashes per iteration. Because argon2 is **memory-hard** (19 MiB/hash),
high concurrency saturates memory bandwidth and per-hash time balloons — so this
flow is **bound well below 80 TPS** with production argon2 on a single node
(measured ~37 full-flows/s sustained at 100%, contended dev box). Use it to
measure the registration/login path, not peak API throughput. Cap k6's VU pool
(`MAX_VUS`) to avoid a runaway-VU thrash spiral at the ceiling.

### `FLOW=throughput` — `k6/throughput-flow.js`
The realistic high-throughput path. Each VU authenticates **once** (register +
login, not measured), then the measured steady-state is authenticated reads:

| # | Step        | Type | What it does |
|---|-------------|------|--------------|
| 1 | Get Profile | Real | `GET /api/v1/auth/me` — JWT-validated. |
| 2 | Get User    | Real | `GET /api/v1/users/{id}`. |
| 3 | List Users  | Real | `GET /api/v1/users?limit=20`. |

This is how real high-RPS traffic behaves — authenticate per session, reuse the
JWT — so password hashing stays off the hot path. **Hits 100 TPS @ 100% with
production argon2, no scaling.**

**Type** semantics: `Real` = hits the real service + database. `Simulated` /
`Mocked` are available for flows that stub a dependency.

## Metrics reported
Per step: **Avg, P50, P95, P99, Type, Pass, Fail, Throughput**. Plus an
**E2E Total** (Avg/P50/P95/P99), **Success Rate**, **Throughput**
(target / submit / completion), **Status**, and **Config**.

## Quick start (two terminals)
Run the server and the load generator as **separate** top-level processes — this
gives the server normal scheduling/QoS. (On macOS, a server backgrounded *inside*
the load script inherits background QoS, gets pinned to efficiency cores, and
collapses under load — so don't co-locate them.)

```bash
docker compose up -d                 # Postgres + Redis

# Terminal A — start the API (release build, rate limit off):
./tests/load/serve.sh

# Terminal B — run the standard test (100 TPS for 60s):
./tests/load/load-test.sh
```
Tune the generator with env vars:
```bash
RPS=80 DURATION=60s ./tests/load/load-test.sh
```

**Standard test = 100 TPS for 60s.** `serve.sh` raises `RATE_LIMIT_MAX_REQUESTS`
so the limiter doesn't skew results, and builds in **release** (argon2 is ~50×
faster than a debug build — debug makes register/login appear to fail under load).

## Against any running API
```bash
BASE_URL=http://your-host:8080 RPS=80 DURATION=60s bun run tests/load/run.ts
```

Re-render the last run without re-testing:
```bash
bun run tests/load/report.ts tests/load/results/summary.json
```

## Files
- `k6/throughput-flow.js` — default flow: auth-once then authenticated reads.
- `k6/full-flow.js` — full register→login→profile→list every iteration.
- `run.ts` — Bun orchestrator: preflight `/api/v1/health`, run k6, render the table.
- `report.ts` — Bun reporter: turns `results/summary.json` into the Step Breakdown table.
- `serve.sh` — starts the API in the foreground (release, rate limit off) for terminal A.
- `load-test.sh` — runs the generator against the running API for terminal B.
- `results/` — generated summaries (gitignored).

## Notes
- Raise `RATE_LIMIT_MAX_REQUESTS` when load testing; otherwise the per-IP limiter
  returns 429s and inflates the Fail counts.
- Each iteration uses a unique email, so registrations don't collide.

## Measured capacity (release build, single 8-core dev node, PRODUCTION argon2)

| Flow | Target | Actual | Success | E2E P99 | Verdict |
|------|--------|--------|---------|---------|---------|
| throughput | **100 TPS** | **100/s** | **100%** | **15ms** | ✅ |
| full | 50 TPS | ~50/s | ~100% | 0.3–1.1s | ✅ |
| full | 80 TPS | ~80/s | ~99.7% | ~0.24s | ✅ |
| full | 100 TPS | ~35–97/s | saturates | up to 68s | ❌ |

**100 TPS @ 100% with production argon2** is achieved by the `throughput` flow:
authenticate once per session, then drive the authenticated business endpoints —
no hashing on the hot path. This is the realistic shape of high-RPS API traffic.

The `full` flow is argon2-bound (2 hashes/iteration) and tops out around ~80 TPS
with production hashing — by design (password hashing is meant to be costly and
per-session, not per-request).

### Other levers (if you must run register/login at high RPS)
- Lower argon2 cost via `ARGON2_*` (see `.env.example`); `serve.sh` honors caller
  overrides. **Trade-off: weaker hashing** — keep strong defaults in production.
  ```bash
  ARGON2_MEMORY_KIB=4096 ARGON2_ITERATIONS=1 ./tests/load/serve.sh
  FLOW=full RPS=100 ./tests/load/load-test.sh
  ```

**Always load test with a release build.** A debug build makes argon2 ~50× slower
(register ~3s vs ~30ms), which collapses results and is not representative.

[k6]: https://k6.io
[Bun]: https://bun.sh
