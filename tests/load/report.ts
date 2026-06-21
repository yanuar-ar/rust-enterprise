// Bun reporter — renders the k6 summary JSON as a Step Breakdown table.
//
// Usage: bun run tests/load/report.ts [path/to/summary.json]
// Normally invoked automatically by run.ts after the k6 run.

interface Step {
  index: number;
  label: string;
  type: string;
  avg: number;
  p50: number;
  p95: number;
  p99: number;
  pass: number;
  fail: number;
}

interface Summary {
  config: { rps: number; duration: string; base_url: string; mode: string };
  durationMs: number;
  iterations: number;
  steps: Step[];
  e2e: { avg: number; p50: number; p95: number; p99: number; pass: number; fail: number };
}

/** Format milliseconds as `8.4ms` (<1s) or `1.59s` (>=1s). */
function dur(ms: number): string {
  if (!isFinite(ms) || ms <= 0) return "0ms";
  return ms >= 1000 ? `${(ms / 1000).toFixed(2)}s` : `${ms.toFixed(1)}ms`;
}

function rate(count: number, durationMs: number): string {
  const s = durationMs / 1000;
  return s > 0 ? `${(count / s).toFixed(2)}/s` : "0.00/s";
}

function pad(s: string, w: number): string {
  return s.length >= w ? s : s + " ".repeat(w - s.length);
}

export function renderReport(summaryPath: string): string {
  const raw = require("fs").readFileSync(summaryPath, "utf8");
  const sum: Summary = JSON.parse(raw);

  const cols = [
    ["Step", 22],
    ["Type", 11],
    ["Avg", 9],
    ["P50", 9],
    ["P95", 9],
    ["P99", 9],
    ["Pass", 6],
    ["Fail", 6],
    ["Throughput", 11],
  ] as const;

  const header =
    "  | " + cols.map(([n, w]) => pad(n, w)).join(" | ") + " |";
  const divider =
    "  |" + cols.map(([, w]) => "-".repeat(w + 2)).join("|") + "|";

  const rows = sum.steps.map((s) => {
    const cells = [
      `${s.index}. ${s.label}`,
      s.type,
      dur(s.avg),
      dur(s.p50),
      dur(s.p95),
      dur(s.p99),
      String(s.pass),
      String(s.fail),
      rate(s.pass + s.fail, sum.durationMs),
    ];
    return "  | " + cells.map((c, i) => pad(c, cols[i][1])).join(" | ") + " |";
  });

  const total = sum.e2e.pass + sum.e2e.fail;
  const successPct = total > 0 ? ((sum.e2e.pass / total) * 100).toFixed(1) : "0.0";

  const lines: string[] = [];
  lines.push("Step Breakdown:");
  lines.push(header);
  lines.push(divider);
  lines.push(...rows);
  lines.push("");
  lines.push(
    `E2E Total:    Avg ${dur(sum.e2e.avg)} | P50 ${dur(sum.e2e.p50)} | P95 ${dur(sum.e2e.p95)} | P99 ${dur(sum.e2e.p99)}`,
  );
  lines.push(`Success Rate: ${successPct}% (${sum.e2e.pass}/${total})`);
  lines.push(
    `Throughput:   target=${Number(sum.config.rps).toFixed(2)}/s ` +
      `submit=${rate(sum.iterations, sum.durationMs)} (${sum.iterations}) ` +
      `completion=${rate(sum.e2e.pass, sum.durationMs)} (${sum.e2e.pass})`,
  );
  lines.push(`Status:       COMPLETED=${sum.e2e.pass}`);
  lines.push(
    `Config:       RPS ${sum.config.rps} | Duration ${sum.config.duration} | ` +
      `Mode ${sum.config.mode} | Target ${sum.config.base_url}`,
  );

  return lines.join("\n");
}

if (import.meta.main) {
  const path = process.argv[2] || "tests/load/results/summary.json";
  console.log(renderReport(path));
}
