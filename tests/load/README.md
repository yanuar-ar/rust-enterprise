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

## Quick start (one command)
```bash
docker compose up -d            # Postgres + Redis
./tests/load/load-test.sh       # boots API (raised rate limit), runs, reports, tears down
```
Tune it with env vars:
```bash
RPS=10 DURATION=60s ./tests/load/load-test.sh
```

## Against an already-running API
```bash
# Run the API with a high rate limit so the limiter doesn't skew results:
RATE_LIMIT_MAX_REQUESTS=100000000 cargo run

# In another shell:
cd tests/load && bun install   # (no deps, but creates the workspace) — optional
BASE_URL=http://127.0.0.1:8080 RPS=5 DURATION=30s bun run tests/load/run.ts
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
- `load-test.sh` — all-in-one wrapper (boots the API and tears it down).
- `results/` — generated summaries (gitignored).

## Notes
- Raise `RATE_LIMIT_MAX_REQUESTS` when load testing; otherwise the per-IP limiter
  returns 429s and inflates the Fail counts.
- Each iteration uses a unique email, so registrations don't collide.

[k6]: https://k6.io
[Bun]: https://bun.sh
