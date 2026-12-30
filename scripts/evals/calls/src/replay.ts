// Replays scripted calls against the real app and the real board page, and scores each one.
//   node replay.ts --binary PATH [--label NAME] [--only a,b] [--json FILE] [--keep]

import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import process from "node:process";
import { parseArgs } from "node:util";

import { launch } from "./page.ts";
import { Run } from "./run.ts";
import { scenarios } from "./scenarios/index.ts";
import { judge, passes, score, type Scores, type Verdict } from "./score.ts";

/** The longest a scenario may take before it counts as failed. */
const MOST_MS = 150_000;

const { values } = parseArgs({
  options: {
    binary: { type: "string" },
    label: { type: "string", default: "run" },
    only: { type: "string" },
    json: { type: "string" },
    keep: { type: "boolean", default: false },
  },
});
const binary = values.binary === undefined ? undefined : resolve(values.binary);
if (binary === undefined || !existsSync(binary)) {
  process.stderr.write("usage: replay.ts --binary PATH [--label NAME] [--only a,b] [--json FILE] [--keep]\n");
  process.exit(2);
}
const only = values.only?.split(",");
const speech = join(import.meta.dirname, "speech.ts");
const root = mkdtempSync(join(tmpdir(), "dwm-replay-"));

const show = (v: Verdict): string => {
  const got = v.value === undefined ? "missing" : Number.isFinite(v.value) ? String(v.value) : "never";
  return `${v.name} ${got} (limit ${String(v.limit)})`;
};

const browser = await launch();
const rows: { name: string; covers: readonly string[]; ok: boolean; verdicts: readonly Verdict[]; note: string; scores: Scores }[] = [];
try {
  for (const scenario of scenarios.filter((s) => only === undefined || only.includes(s.name))) {
    const started = Date.now();
    let run: Run | undefined;
    let note = "";
    let verdicts: readonly Verdict[] = [];
    let scores: Scores = {};
    try {
      run = await Run.begin(browser, binary, speech, root, scenario.name);
      const play = scenario.play(run);
      // If it is still running when the time is up, what it does after that is nobody's business.
      play.catch(() => undefined);
      let timer: NodeJS.Timeout | undefined;
      const late = new Promise<"late">((done) => {
        timer = setTimeout(() => {
          done("late");
        }, MOST_MS);
      });
      const how = await Promise.race([play.then(() => "done" as const), late]);
      clearTimeout(timer);
      if (how === "late") note = "took too long";
      const trace = run.trace();
      scores = score(trace, scenario.expect);
      verdicts = judge(scores, scenario.limits);
      if (values.keep) {
        writeFileSync(join(root, `${scenario.name}.trace.json`), JSON.stringify(trace));
        await run.person.page.keyboard.press("Shift+Digit1");
        await run.person.page.waitForTimeout(800);
        await run.person.page.screenshot({ path: join(root, `${scenario.name}.png`) });
      }
    } catch (error) {
      note = `could not run: ${error instanceof Error ? error.message : String(error)}`;
    } finally {
      await run?.finish();
    }
    const ok = note === "" && passes(verdicts);
    rows.push({ name: scenario.name, covers: scenario.covers, ok, verdicts, note, scores });
    const seconds = Math.round((Date.now() - started) / 1_000);
    process.stdout.write(`${ok ? "PASS" : "FAIL"} ${scenario.name} [${scenario.covers.join(",")}] ${String(seconds)} s ${note}\n`);
    for (const v of verdicts) process.stdout.write(`    ${v.ok ? "ok  " : "FAIL"} ${show(v)}${v.ok ? "" : ` worst: ${v.worst}`}\n`);
  }
} finally {
  await browser.close();
  if (values.keep) process.stdout.write(`kept in ${root}\n`);
  else rmSync(root, { recursive: true, force: true });
}
const failed = rows.filter((r) => !r.ok).length;
process.stdout.write(`${values.label}: ${String(rows.length - failed)} of ${String(rows.length)} passed\n`);
if (values.json !== undefined) writeFileSync(values.json, `${JSON.stringify({ label: values.label, rows }, null, 1)}\n`);
process.exit(failed === 0 ? 0 : 1);
