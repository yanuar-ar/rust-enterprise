# Load tests (K6 + Bun)

Load test for the **significant business flow** of the API, driven by [k6] and
orchestrated/reported with [Bun].

## The flow under test
Each iteration runs the full auth journey end-to-end against the live API + DB:

| # | Step          | Type | What it does |
|---|---------------|------|--------------|
| 1 | Register      | Real | `POST /auth/register` — create an account (argon2 hash, DB insert). |
| 2 | Login         | Real | `POST /auth/login` — verify credentials, issue a JWT. |
| 3 | Get Profile   | Real | `GET /auth/me` — call the JWT-protected route. |
| 4 | List Users    | Real | `GET /users?limit=20` — read-side query. |

**Type** semantics: `Real` = the step hits the real service + database.
`Simulated` / `Mocked` are available for flows that stub a dependency (none here,
but the column mirrors flows like the on-chain example where some steps differ).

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
- `k6/full-flow.js` — the k6 script: per-step `Trend`/`Counter` metrics + `handleSummary`
  writing `results/summary.json`.
- `run.ts` — Bun orchestrator: preflight `/health`, run k6, render the table.
- `report.ts` — Bun reporter: turns `results/summary.json` into the Step Breakdown table.
- `serve.sh` — starts the API in the foreground (release, rate limit off) for terminal A.
- `load-test.sh` — runs the generator against the running API for terminal B.
- `results/` — generated summaries (gitignored).

## Notes
- Raise `RATE_LIMIT_MAX_REQUESTS` when load testing; otherwise the per-IP limiter
  returns 429s and inflates the Fail counts.
- Each iteration uses a unique email, so registrations don't collide.

## Measured capacity (release build, single 8-core dev node)

With **default** argon2 (OWASP: 19 MiB, t=2) — auth is CPU-bound:
| Target | Actual throughput | Success | E2E P99 | Verdict |
|--------|-------------------|---------|---------|---------|
| 50 TPS | ~50/s | ~100% | 0.3–1.1s | ✅ |
| 80 TPS | ~80/s | ~99.7% | ~0.24s | ✅ |
| 100 TPS | ~35/s | 96.8% of reduced load | ~68s | ❌ saturates |

With a **lighter** argon2 profile (4 MiB, t=1, p=1) — auth is no longer the bottleneck:
| Target | Actual throughput | Success | E2E P99 | Verdict |
|--------|-------------------|---------|---------|---------|
| 100 TPS | **99.99/s** | **100%** | **49ms** | ✅ |

### Reaching 100 TPS
Tune argon2 cost via env (see `ARGON2_*` in `.env.example`). `serve.sh` honors
overrides from the caller:
```bash
ARGON2_MEMORY_KIB=4096 ARGON2_ITERATIONS=1 ARGON2_PARALLELISM=1 ./tests/load/serve.sh
RPS=100 DURATION=60s ./tests/load/load-test.sh
```
**Trade-off:** lighter params = weaker password hashing. Keep strong defaults in
production and scale horizontally (multiple instances + load balancer, bigger sqlx
pool/worker count) instead, or pick a profile that meets both your security bar and
throughput target.

**Always load test with a release build.** A debug build makes argon2 ~50× slower
(register ~3s vs ~30ms), which collapses results and is not representative.

[k6]: https://k6.io
[Bun]: https://bun.sh
