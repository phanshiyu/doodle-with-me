// Replays scripted calls against the real app and the real board page, and scores each one.
//   node replay.ts --binary PATH [--label NAME] [--only a,b] [--json FILE] [--keep] [--at-once N] [--repeat N]

import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import process from "node:process";
import { parseArgs } from "node:util";

import type { Browser } from "@playwright/test";

import { launch } from "./page.ts";
import { Run } from "./run.ts";
import { LINES, TURN, type Scenario } from "./scenario.ts";
import { scenarios } from "./scenarios/index.ts";
import { judge, passes, score, type Scores, type Verdict } from "./score.ts";
import { writeWav } from "./wav.ts";

/** The longest a scenario may take before it counts as failed. */
const MOST_MS = 150_000;

const { values } = parseArgs({
  options: {
    binary: { type: "string" },
    label: { type: "string", default: "run" },
    only: { type: "string" },
    json: { type: "string" },
    keep: { type: "boolean", default: false },
    "at-once": { type: "string", default: "3" },
    // Plays each chosen scenario this many times, to see how often one fails.
    repeat: { type: "string", default: "1" },
  },
});
const atOnce = Number(values["at-once"]);
const repeat = Number(values.repeat);
const binary = values.binary === undefined ? undefined : resolve(values.binary);
if (binary === undefined || !existsSync(binary)) {
  process.stderr.write("usage: replay.ts --binary PATH [--label NAME] [--only a,b] [--json FILE] [--keep] [--at-once N] [--repeat N]\n");
  process.exit(2);
}
if (!Number.isInteger(atOnce) || atOnce < 1 || !Number.isInteger(repeat) || repeat < 1) {
  process.stderr.write("--at-once and --repeat are whole numbers, 1 or more\n");
  process.exit(2);
}
const only = values.only?.split(",");
const speech = join(import.meta.dirname, "speech.ts");
const root = mkdtempSync(join(tmpdir(), "dwm-replay-"));

const show = (v: Verdict): string => {
  const got = v.value === undefined ? "missing" : Number.isFinite(v.value) ? String(v.value) : "never";
  return `${v.name} ${got} (limit ${String(v.limit)})`;
};

interface Row {
  readonly name: string;
  readonly covers: readonly string[];
  readonly ok: boolean;
  readonly verdicts: readonly Verdict[];
  readonly note: string;
  readonly scores: Scores;
  readonly seconds: number;
}

const began = Date.now();
// The pretend microphone is silent, so that nothing but what a scenario says reaches the app. A
// scenario about sound that speech hears no words in has a browser with a tone.
const silence = join(root, "silence.wav");
const tone = join(root, "tone.wav");
writeWav(silence, false);
writeWav(tone, true);
const browser = await launch(silence);
let loud: Promise<Browser> | undefined;
const browserFor = (scenario: Scenario): Promise<Browser> | Browser => {
  if (scenario.sound !== "loud") return browser;
  loud ??= launch(tone);
  return loud;
};

/** One scenario, start to end, in a page and an app of its own. */
const play = async (scenario: Scenario, number: number): Promise<Row> => {
  const started = Date.now();
  const called = repeat === 1 ? scenario.name : `${scenario.name}#${String(number)}`;
  let run: Run | undefined;
  let note = "";
  let verdicts: readonly Verdict[] = [];
  let scores: Scores = {};
  try {
    run = await Run.begin(await browserFor(scenario), binary, speech, root, called, scenario.loadingMs);
    const going = scenario.play(run);
    // If it is still running when the time is up, what it does after that is nobody's business.
    going.catch(() => undefined);
    let timer: NodeJS.Timeout | undefined;
    const late = new Promise<"late">((done) => {
      timer = setTimeout(() => {
        done("late");
      }, MOST_MS);
    });
    const how = await Promise.race([going.then(() => "done" as const), late]);
    clearTimeout(timer);
    if (how === "late") note = "took too long";
    const trace = run.trace();
    scores = score(trace, scenario.expect);
    verdicts = judge(scores, { ...LINES, ...TURN, ...scenario.limits });
    if (values.keep) {
      writeFileSync(join(root, `${called}.trace.json`), JSON.stringify(trace));
      await run.person.page.keyboard.press("Shift+Digit1");
      await run.person.page.waitForTimeout(800);
      await run.person.page.screenshot({ path: join(root, `${called}.png`) });
    }
  } catch (error) {
    note = `could not run: ${error instanceof Error ? error.message : String(error)}`;
  } finally {
    await run?.finish();
  }
  const ok = note === "" && passes(verdicts);
  const seconds = Math.round((Date.now() - started) / 1_000);
  // Written in one piece, so that scenarios finishing together don't mix their lines.
  const lines = [`${ok ? "PASS" : "FAIL"} ${called} [${scenario.covers.join(",")}] ${String(seconds)} s ${note}`];
  for (const v of verdicts) lines.push(`    ${v.ok ? "ok  " : "FAIL"} ${show(v)}${v.ok ? "" : ` worst: ${v.worst}`}`);
  process.stdout.write(`${lines.join("\n")}\n`);
  return { name: called, covers: scenario.covers, ok, verdicts, note, scores, seconds };
};

const chosen = scenarios
  .filter((s) => only === undefined || only.includes(s.name))
  .flatMap((scenario) => Array.from({ length: repeat }, (_, i) => ({ scenario, number: i + 1 })));
const rows: (Row | undefined)[] = chosen.map(() => undefined);
try {
  // Each scenario has its own app, context and page, so several can play while the computer is
  // mostly idle. Each worker takes the next one that is left.
  let next = 0;
  const worker = async (): Promise<void> => {
    for (let i = next++; i < chosen.length; i = next++) {
      const next_ = chosen[i];
      if (next_ !== undefined) rows[i] = await play(next_.scenario, next_.number);
    }
  };
  await Promise.all(Array.from({ length: Math.min(atOnce, chosen.length) }, worker));
} finally {
  await browser.close();
  await (await loud)?.close();
  if (values.keep) process.stdout.write(`kept in ${root}\n`);
  else rmSync(root, { recursive: true, force: true });
}
const done = rows.flatMap((row) => (row === undefined ? [] : [row]));
const failed = done.filter((r) => !r.ok).length;
process.stdout.write(`${values.label}: ${String(done.length - failed)} of ${String(done.length)} passed, ${String(Math.round((Date.now() - began) / 1_000))} s, ${String(atOnce)} at once\n`);
if (values.json !== undefined) writeFileSync(values.json, `${JSON.stringify({ label: values.label, atOnce, rows: done }, null, 1)}\n`);
process.exit(failed === 0 ? 0 : 1);
