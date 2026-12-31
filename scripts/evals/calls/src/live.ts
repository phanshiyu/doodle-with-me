// Real Claude Code against a scripted person. Costs money: it prints what it expects to cost first.
//   node live.ts --binary PATH [--script NAME] [--half practice|judge] [--runs N] [--out DIR] [--dry] [--at-once N]

import { type ChildProcess, spawn } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import process from "node:process";
import { createInterface } from "node:readline";
import { parseArgs } from "node:util";

import { Control } from "./app.ts";
import { type Obj, field, isObj, list, num, parse, text } from "./json.ts";
import { launch, Person } from "./page.ts";
import { Run, sleep } from "./run.ts";
import { LINES } from "./scenario.ts";
import { judge, passes, score, type Verdict } from "./score.ts";

/** Scores a live call may leave unjudged: they need a look the agent may never make. */
const UNJUDGED: ReadonlySet<string> = new Set(["look_missing_lines"]);
import { live, type LiveScript } from "./live-scripts/index.ts";

/** What a minute of a call cost in the first runs of Opus at low effort: 25 to 56 cents for calls of 1.4 to 3 minutes. */
const DOLLARS_PER_MINUTE = 0.15;
/** The longest a call may run, and how long it gets to end by itself after the person hangs up. */
const MOST_MINUTES = 14;
const END_SECONDS = 25;
const MODEL = "opus";

const { values } = parseArgs({
  options: {
    binary: { type: "string" },
    script: { type: "string" },
    half: { type: "string" },
    runs: { type: "string", default: "3" },
    out: { type: "string" },
    dry: { type: "boolean", default: false },
    "at-once": { type: "string", default: "2" },
  },
});
const runs = Number(values.runs);
const atOnce = Number(values["at-once"]);
const chosen = live.filter((s) => (values.script === undefined || s.name === values.script) && (values.half === undefined || s.half === values.half));
if (values.binary === undefined || chosen.length === 0 || !Number.isInteger(runs) || runs < 1 || !Number.isInteger(atOnce) || atOnce < 1) {
  process.stderr.write(`usage: live.ts --binary PATH [--script ${live.map((s) => s.name).join("|")}] [--half practice|judge] [--runs N] [--out DIR] [--dry] [--at-once N]\n`);
  process.exit(2);
}
const binary = resolve(values.binary);

const minutes = chosen.reduce((sum, s) => sum + s.minutes, 0) * runs;
process.stdout.write(
  `${String(chosen.length)} script(s) x ${String(runs)} run(s): about ${String(minutes)} minutes of calls and $${(minutes * DOLLARS_PER_MINUTE).toFixed(1)} of Claude ${MODEL} at low effort, ${String(atOnce)} at a time.\n`,
);
if (values.dry) process.exit(0);

const out = values.out ?? mkdtempSync(join(tmpdir(), "dwm-live-"));
mkdirSync(out, { recursive: true });
const speech = join(import.meta.dirname, "speech.ts");
const prompt = readFileSync(join(import.meta.dirname, "..", "start.txt"), "utf8").trim();

interface Pending {
  readonly name: string;
  readonly args: Obj;
  readonly start: number;
}

/** What a tool answered, as `App.tool` makes it: the JSON, with the map under its name. */
const answer = (content: unknown): Obj => {
  const blocks = typeof content === "string" ? [content] : list(content).map((b) => text(field(b, "text")));
  const value = parse(blocks[0] ?? "");
  const result: Record<string, unknown> = isObj(value) ? { ...value } : { error: blocks[0] ?? "" };
  const [heading, map] = (blocks[1] ?? "").split(/:\n/u, 2);
  if (heading !== undefined && map !== undefined && ["map", "board_now"].includes(heading)) result[heading] = map;
  return result;
};

interface Outcome {
  readonly ok: boolean;
  readonly cost: number;
  readonly turns: number;
  readonly seconds: number;
  readonly verdicts: readonly Verdict[];
}

const oneRun = async (script: LiveScript, n: number): Promise<Outcome> => {
  const dir = join(out, `${script.name}-${String(n)}`);
  rmSync(dir, { recursive: true, force: true });
  for (const sub of ["project", "tmp", "models"]) mkdirSync(join(dir, sub), { recursive: true });
  const control = new Control(join(dir, "control"));
  await control.open();
  const link = join(dir, "link");
  writeFileSync(join(dir, "browser"), `#!/bin/sh\nprintf '%s\\n' "$1" > '${link}.new' && mv '${link}.new' '${link}'\n`);
  writeFileSync(
    join(dir, "app"),
    `#!/bin/sh\nexport DWM_CONTROL='${control.where}'\nexec '${binary}' --speech '${speech}' --models '${join(dir, "models")}' --browser '${join(dir, "browser")}' 2>>'${join(dir, "app.log")}'\n`,
  );
  chmodSync(join(dir, "browser"), 0o755);
  chmodSync(join(dir, "app"), 0o755);
  writeFileSync(join(dir, "mcp.json"), JSON.stringify({ mcpServers: { "doodle-with-me": { command: join(dir, "app"), args: [] } } }));
  const hook = { type: "command", command: `env TMPDIR='${join(dir, "tmp")}' '${binary}' hook`, timeout: 2 };
  writeFileSync(join(dir, "settings.json"), JSON.stringify({ hooks: { PreToolUse: [{ matcher: "*", hooks: [hook] }] } }));

  const browser = await launch();
  const t0 = Date.now();
  let claude: ChildProcess | undefined;
  let cost = 0;
  let turns = 0;
  try {
    claude = spawn(
      "claude",
      [
        "-p", "--output-format", "stream-json", "--verbose",
        "--mcp-config", join(dir, "mcp.json"), "--strict-mcp-config", "--setting-sources", "",
        "--settings", join(dir, "settings.json"), "--disable-slash-commands",
        "--allowedTools", "mcp__doodle-with-me", "Read", "Glob", "Grep",
        "--model", MODEL, "--effort", "low", "--no-session-persistence",
        "--append-system-prompt", prompt, "--", "Doodle with me.",
      ],
      { cwd: join(dir, "project"), env: { ...process.env, TMPDIR: join(dir, "tmp") }, stdio: ["ignore", "pipe", "pipe"], detached: true },
    );
    const raw = join(dir, "out.jsonl");
    const lines: string[] = [];
    const pending = new Map<string, Pending>();
    const seen: { run: Run | undefined } = { run: undefined };
    createInterface({ input: claude.stdout ?? process.stdin }).on("line", (line) => {
      lines.push(line);
      const message = parse(line);
      const now = Date.now() - t0;
      const type = text(field(message, "type"));
      if (type === "result") {
        cost = num(field(message, "total_cost_usd"));
        turns = num(field(message, "num_turns"));
      }
      for (const block of list(field(field(message, "message"), "content"))) {
        const kind = text(field(block, "type"));
        if (type === "assistant" && kind === "tool_use" && text(field(block, "name")).startsWith("mcp__doodle-with-me__")) {
          const args = field(block, "input");
          pending.set(text(field(block, "id")), { name: text(field(block, "name")).split("__").at(-1) ?? "", args: isObj(args) ? args : {}, start: now });
        } else if (type === "user" && kind === "tool_result") {
          const found = pending.get(text(field(block, "tool_use_id")));
          if (found !== undefined) {
            pending.delete(text(field(block, "tool_use_id")));
            seen.run?.record({ ...found, end: now, result: answer(field(block, "content")) });
          }
        }
      }
    });
    // The board opens when the agent has called start.
    for (let i = 0; i < 600 && !existsLink(link); i += 1) await sleep(100);
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: ["microphone"] });
    const person = new Person(await context.newPage(), () => Date.now() - t0);
    const run = new Run(control, undefined, person, `${script.name}-${String(n)}`, t0);
    seen.run = run;
    await person.join(readFileSync(link, "utf8").trim());
    let timer: NodeJS.Timeout | undefined;
    const late = new Promise<void>((done) => {
      timer = setTimeout(done, MOST_MINUTES * 60_000);
    });
    await Promise.race([script.play(run), late]);
    clearTimeout(timer);
    await sleep(6_000);
    await person.hangUp();
    for (let i = 0; i < END_SECONDS * 10 && claude.exitCode === null; i += 1) await sleep(100);
    writeFileSync(raw, `${lines.join("\n")}\n`);
    const trace = run.trace();
    const scores = score(trace, script.expect);
    const verdicts = judge(scores, { ...LINES, ...script.limits }, UNJUDGED);
    writeFileSync(join(dir, "trace.json"), JSON.stringify(trace));
    const summary = { ok: passes(verdicts), cost, turns, seconds: Math.round((Date.now() - t0) / 1_000), verdicts };
    // JSON has no infinity: a thing that never came is written as "never".
    const written = verdicts.map((v) => ({ ...v, value: v.value === Number.POSITIVE_INFINITY ? "never" : v.value }));
    writeFileSync(join(dir, "result.json"), JSON.stringify({ script: script.name, run: n, ...summary, verdicts: written, scores }, null, 1));
    await context.close();
    return summary;
  } finally {
    if (claude?.pid !== undefined && claude.exitCode === null) {
      try {
        process.kill(-claude.pid);
      } catch {
        // It ended by itself in the meantime.
      }
    }
    await browser.close();
    control.close();
  }
};

const existsLink = (path: string): boolean => {
  try {
    readFileSync(path);
    return true;
  } catch {
    return false;
  }
};

const show = (v: Verdict): string => `${v.ok ? "ok  " : "FAIL"} ${v.name} ${v.value === undefined ? "missing" : v.value === Number.POSITIVE_INFINITY ? "never" : String(v.value)} (limit ${String(v.limit)})${v.ok ? "" : ` worst: ${v.worst}`}`;

let spent = 0;
let failed = 0;
// Each call has its own app, browser and folder, so some can run together. The cost is the same;
// the time is shorter. Each worker takes the next call that is left.
const jobs = chosen.flatMap((script) => Array.from({ length: runs }, (_, i) => ({ script, n: i + 1 })));
let next = 0;
const worker = async (): Promise<void> => {
  for (let i = next++; i < jobs.length; i = next++) {
    const job = jobs[i];
    if (job === undefined) continue;
    const summary = await oneRun(job.script, job.n);
    spent += summary.cost;
    if (!summary.ok) failed += 1;
    const lines = [`${summary.ok ? "PASS" : "FAIL"} ${job.script.name} [${job.script.half}] run ${String(job.n)}: ${String(summary.seconds)} s, $${summary.cost.toFixed(2)}, ${String(summary.turns)} turns`];
    for (const v of summary.verdicts) lines.push(`    ${show(v)}`);
    process.stdout.write(`${lines.join("\n")}\n`);
  }
};
await Promise.all(Array.from({ length: Math.min(atOnce, jobs.length) }, worker));
process.stdout.write(`done: ${String(chosen.length * runs - failed)} of ${String(chosen.length * runs)} passed, $${spent.toFixed(2)} spent, results in ${out}\n`);
process.exit(failed === 0 ? 0 : 1);
