// Scores of a whole call, worked out by code from the board over time and the tool calls.
// Every score is a number where lower is better, and names its worst case.

import {
  alongEach,
  endOn,
  formOf,
  goesThrough,
  grown,
  inside,
  isArrow,
  isWords,
  onEachOther,
  onTopOfEachOther,
  partOf,
  rect,
  segments,
  shareOn,
  units,
  type Unit,
} from "./geometry.ts";
import { crowd } from "./crowd.ts";
import { answeredUnread, refusedForScraps } from "./answers.ts";
import { field, flag, list, obj, text } from "./json.ts";
import type { Act, Board, Call, Item, Trace } from "./trace.ts";
import { goAheadEarly, silenceSaid, silenceTold, statusFlicker, statusGap } from "./whose.ts";

/** What the scenario knows that the code could not: the right answer, written before the run. */
export interface Expect {
  /** Things that must exist once only, as patterns on the label. */
  readonly once: readonly RegExp[];
  /** The person asked to use the diagram that is there: no other may start. */
  readonly reuse: boolean;
  /** Names of the plans that were there already, or may be changed. */
  readonly plans: readonly string[];
  /** Things that were dropped or are not there: the last look must not list them. */
  readonly gone: readonly string[];
  /** How many reasons the agent has to write, because the drawing cannot be had without one. */
  readonly reasons?: number;
  /** How many calls have to be refused, because they break the rule and nothing excuses them. */
  readonly refusals?: number;
  /** Words that must not be on the board at the end: what a refused call was to draw. */
  readonly never?: readonly string[];
}

export const NOTHING: Expect = { once: [], reuse: false, plans: [], gone: [] };

export interface Metric {
  /** `undefined` when it could not be measured, which is a failure wherever a limit is set. */
  readonly value: number | undefined;
  readonly worst: string;
}

export type Scores = Readonly<Record<string, Metric>>;
export type Limits = Readonly<Record<string, number>>;

export interface Verdict {
  readonly name: string;
  readonly value: number | undefined;
  readonly limit: number;
  readonly ok: boolean;
  readonly worst: string;
}

export const norm = (words: string): string =>
  words
    .toLowerCase()
    .replace(/[^\p{L}\p{N}\s>]/gu, " ")
    .replace(/\s+/gu, " ")
    .trim();

const median = (values: readonly number[]): number | undefined => {
  const sorted = [...values].sort((a, b) => a - b);
  const middle = sorted[Math.floor(sorted.length / 2)];
  return middle;
};

const nameOf = (u: Unit): string => (u.label === "" ? u.id : u.label);

/** Every line of words on the board, normalised. */
export const lines = (board: Board): readonly string[] =>
  board
    .filter(isWords)
    .flatMap((t) => t.text.split("\n"))
    .map((l) => norm(l.replace(/^\s*[•\-*○◦]\s*/u, "")))
    .filter((l) => l !== "");

const FORM_NAMES: ReadonlySet<string> = new Set(["database", "queue", "cache", "storage"]);

/** Whether words are on the board: as a label, a line or a part of either. */
export const present = (board: Board, label: string): boolean => {
  // "a|b" is either: the agent may call a thing what it likes.
  if (label.includes("|")) return label.split("|").some((part) => present(board, part));
  const n = norm(label);
  // What a thing looks like says what it is, whatever words are on it.
  if (FORM_NAMES.has(n) && units(board).some((u) => formOf(board, u) === n)) return true;
  if (n.includes(">")) {
    const [from, to] = n.split(">").map((p) => p.trim());
    return from !== undefined && to !== undefined && joined(board, from, to);
  }
  return n !== "" && lines(board).some((l) => l.includes(n));
};

const named = (all: readonly Unit[], label: string): Unit | undefined =>
  all.find((u) => norm(u.label) === norm(label)) ?? all.find((u) => norm(u.label).includes(norm(label)));

/** Whether an arrow runs from the thing called `from` to the one called `to`, by where it really lies. */
export const joined = (board: Board, from: string, to: string): boolean => {
  const all = units(board);
  const a = named(all, from);
  const b = named(all, to);
  if (a === undefined || b === undefined) return false;
  return board.filter(isArrow).some((arrow) => {
    const start = endOn(arrow.from, all);
    const end = endOn(arrow.to, all);
    return (start?.id === a.id && end?.id === b.id) || (start?.id === b.id && end?.id === a.id && arrow.startId !== undefined);
  });
};

const personTouched = (trace: Trace, until: number): ReadonlySet<string> =>
  new Set(trace.moments.filter((m) => m.by === "shapes" && m.t <= until).flatMap((m) => m.changed));

interface Fault {
  readonly key: string;
  readonly kind: "overlap" | "words";
}

/** What lies on what, among things the person has not moved. */
export const overlaps = (board: Board, touched: ReadonlySet<string>): readonly Fault[] => {
  const all = units(board).filter((u) => !u.members.some((m) => touched.has(m.id)));
  const faults: Fault[] = [];
  all.forEach((a, i) => {
    for (const b of all.slice(i + 1)) {
      if (onEachOther(a.box, b.box, a.filled, b.filled)) faults.push({ key: [nameOf(a), nameOf(b)].sort().join(" on "), kind: "overlap" });
    }
  });
  const words = board.filter((t) => isWords(t) && t.containerId === undefined && !touched.has(t.id));
  for (const t of words) {
    const area = Math.max(1, t.width * t.height);
    for (const u of units(board)) {
      if (partOf(u, t) || inside(rect(t), u.box, 1)) continue;
      const w = Math.min(t.x + t.width, u.box.x + u.box.w) - Math.max(t.x, u.box.x);
      const h = Math.min(t.y + t.height, u.box.y + u.box.h) - Math.max(t.y, u.box.y);
      if (w > 4 && h > 4 && (w * h) / area > 0.25) faults.push({ key: `"${t.text.slice(0, 24)}" on ${nameOf(u)}`, kind: "words" });
    }
  }
  return faults;
};

const keys = (faults: readonly Fault[]): ReadonlySet<string> => new Set(faults.map((f) => f.key));

/** Seconds the agent's things were on each other or on words, and the pair that lasted longest. */
export const overlapSeconds = (trace: Trace): Metric => {
  const each = new Map<string, number>();
  let any = 0;
  trace.moments.forEach((m, i) => {
    const next = trace.moments[i + 1]?.t ?? trace.end;
    const seconds = Math.max(0, next - m.t) / 1_000;
    const found = keys(overlaps(m.board, personTouched(trace, m.t)));
    if (found.size > 0) any += seconds;
    for (const key of found) each.set(key, (each.get(key) ?? 0) + seconds);
  });
  const [name, seconds] = [...each.entries()].sort((a, b) => b[1] - a[1])[0] ?? ["nothing", 0];
  return { value: round(any), worst: seconds > 0 ? `${name}, ${round(seconds).toString()} s` : "none" };
};

const round = (n: number): number => Math.round(n * 10) / 10;

/** Faults of the final board that are about arrows. */
export const arrowFaults = (board: Board, touched: ReadonlySet<string> = new Set()): { loose: string[]; stacked: string[] } => {
  const all = units(board);
  // An arrow tied to something the person moved goes where they put it: that is theirs.
  const theirs = (a: Item): boolean =>
    [a.startId, a.endId].some((id) => id !== undefined && touched.has(id)) ||
    [endOn(a.from, all), endOn(a.to, all)].some((u) => u?.members.some((m) => touched.has(m.id)) === true);
  const arrows = board.filter((a) => isArrow(a) && !theirs(a));
  const loose = arrows.flatMap((a) => {
    const start = endOn(a.from, all);
    const end = endOn(a.to, all);
    const what = `${start === undefined ? "nothing" : nameOf(start)} > ${end === undefined ? "nothing" : nameOf(end)}`;
    return start === undefined || end === undefined ? [what] : [];
  });
  const stacked: string[] = [];
  arrows.forEach((a, i) => {
    for (const b of arrows.slice(i + 1)) {
      if (onTopOfEachOther(a, b)) {
        const label = (x: Item): string => `${nameOf3(endOn(x.from, all))}>${nameOf3(endOn(x.to, all))}`;
        stacked.push(`${label(a)} and ${label(b)}, ${Math.round(alongEach(a, b)).toString()} px`);
      }
    }
  });
  return { loose, stacked };
};

/** What an arrow does to the things it does not join: runs through them, lays its words on them. And arrows twice between the same two things. */
export const arrowTroubles = (
  board: Board,
  touched: ReadonlySet<string> = new Set(),
): { through: string[]; words: string[]; doubled: string[] } => {
  const all = units(board);
  const theirs = (a: Item): boolean =>
    [a.startId, a.endId].some((id) => id !== undefined && touched.has(id)) ||
    [endOn(a.from, all), endOn(a.to, all)].some((u) => u?.members.some((m) => touched.has(m.id)) === true);
  const arrows = board.filter((a) => isArrow(a) && !theirs(a));
  const through: string[] = [];
  const wordsOn: string[] = [];
  const pairs = new Map<string, string[]>();
  for (const a of arrows) {
    const start = endOn(a.from, all);
    const end = endOn(a.to, all);
    const label = `${nameOf3(start)} > ${nameOf3(end)}`;
    for (const u of all) {
      if (u.id === start?.id || u.id === end?.id) continue;
      // An area round both ends is meant to be crossed.
      const round = (v: Unit | undefined): boolean => v !== undefined && inside(v.box, u.box);
      if (round(start) && round(end)) continue;
      const box = grown(u.box, -6);
      if (segments(a).some(([p, q]) => goesThrough(p, q, box))) through.push(`${label} through ${nameOf(u)}`);
    }
    for (const t of board.filter((b) => isWords(b) && b.containerId === a.id)) {
      for (const u of all) {
        // An area round both ends may hold the words of the arrow.
        const round = (v: Unit | undefined): boolean => v !== undefined && v.id !== u.id && inside(v.box, u.box);
        if (round(start) && round(end)) continue;
        if (shareOn(rect(t), grown(u.box, -3)) > 0.25) wordsOn.push(`words of ${label} on ${nameOf(u)}`);
      }
    }
    if (start !== undefined && end !== undefined) {
      const key = [start.id, end.id].sort().join("|");
      pairs.set(key, [...(pairs.get(key) ?? []), label]);
    }
  }
  const doubled = [...pairs.values()].filter((v) => v.length > 1).map((v) => v.join(" and "));
  return { through, words: wordsOn, doubled };
};

const nameOf3 = (u: Unit | undefined): string => (u === undefined ? "nothing" : nameOf(u));

/** Arrows meant to join two things that don't, by what the agent asked for and where they lie. */
export const wrongEnds = (trace: Trace, board: Board): string[] => {
  const gone = removals(trace.calls).map((r) => norm(r.label));
  return [...new Set(requests(trace.calls).map((r) => norm(r.label)))].filter(
    (label) => label.includes(">") && !gone.includes(label) && !present(board, label),
  );
};

interface Request {
  readonly label: string;
  readonly at: number;
  readonly kind: string;
}

const showName = (target: string): string => {
  const parts = target.split(/\s*(?:->|→|>)\s*/u);
  return parts.length === 2 ? parts.join(">") : target;
};

/** Everything the agent asked to put on the board, from its calls. */
export const requests = (calls: readonly Call[]): readonly Request[] =>
  calls.flatMap((call) => {
    if (call.name !== "say") return [];
    return list(call.args["draw"]).flatMap((raw): Request[] => {
      const d = obj(raw);
      const kind = text(d["kind"]);
      const at = call.start;
      if (["box", "circle", "diamond"].includes(kind)) return [{ label: text(d["label"]), at, kind }];
      if (kind === "text") return [{ label: text(d["text"]) || text(d["label"]), at, kind }];
      if (kind === "arrow" || kind === "line") return [{ label: `${text(d["from"])}>${text(d["to"])}`, at, kind }];
      if (kind === "show") return [{ label: showName(text(d["target"])), at, kind }];
      if (kind === "list") {
        return [
          { label: text(d["label"]), at, kind },
          ...list(d["lines"]).map((l) => ({ label: text(l), at, kind: "line" })),
        ];
      }
      if (kind === "add") return [{ label: text(d["text"]), at, kind: "line" }];
      return [];
    });
  });

/** What the agent took off again, so that its absence is right. */
const removals = (calls: readonly Call[]): readonly { label: string; at: number }[] =>
  calls.flatMap((call) =>
    call.name !== "say"
      ? []
      : list(call.args["draw"]).flatMap((raw) => {
          const d = obj(raw);
          const kind = text(d["kind"]);
          return kind === "erase" || kind === "strike"
            ? [{ label: showName(text(d["target"])) || text(d["text"]), at: call.start }, { label: text(d["text"]), at: call.start }]
            : [];
        }),
  );

/** The share of what was asked for that never appeared, and how often it was asked again. */
export const neverAppeared = (trace: Trace): { share: Metric; again: Metric } => {
  const final = trace.moments.at(-1)?.board ?? [];
  const asked = requests(trace.calls).filter((r) => norm(r.label) !== "");
  const gone = removals(trace.calls);
  const count = new Map<string, number>();
  for (const r of asked) count.set(norm(r.label), (count.get(norm(r.label)) ?? 0) + 1);
  const unique = [...count.keys()].filter((k) => k !== "" && k !== ">");
  const missing = unique.filter((k) => !present(final, k) && !gone.some((g) => norm(g.label) === k || norm(g.label).includes(k)));
  const again = [...count.entries()].filter(([, n]) => n > 1);
  return {
    share: { value: unique.length === 0 ? undefined : round(missing.length / unique.length), worst: missing.slice(0, 5).join("; ") || "none" },
    again: { value: again.reduce((sum, [, n]) => sum + n - 1, 0), worst: again.map(([k, n]) => `${k} x${n.toString()}`).join("; ") || "none" },
  };
};

/** Seconds from asking or agreeing until the thing is on the board. */
export const latency = (trace: Trace): { mid: Metric; worst: Metric } => {
  const times: { what: string; seconds: number }[] = [];
  for (const act of trace.acts) {
    if ((act.kind !== "ask" && act.kind !== "agree") || act.wants === undefined) continue;
    const before = [...trace.moments].reverse().find((m) => m.t <= act.t)?.board ?? [];
    if (present(before, act.wants)) continue;
    const on = trace.moments.find((m) => m.t > act.t && present(m.board, act.wants ?? ""));
    times.push({ what: act.wants, seconds: on === undefined ? Number.POSITIVE_INFINITY : round((on.t - act.t) / 1_000) });
  }
  if (times.length === 0) return { mid: { value: undefined, worst: "nothing was asked for" }, worst: { value: undefined, worst: "nothing was asked for" } };
  const worst = [...times].sort((a, b) => b.seconds - a.seconds)[0];
  return {
    mid: { value: median(times.map((t) => t.seconds)), worst: "" },
    worst: { value: worst?.seconds, worst: worst === undefined ? "" : `${worst.what}, ${worst.seconds === Number.POSITIVE_INFINITY ? "never" : `${worst.seconds.toString()} s`}` },
  };
};

const CLAIM = /\b(here'?s|here is|here are|i'?ve (drawn|added|put)|i (drew|added|put)|you can see|as you can see|now (on|there)|on the board|look at|see the)\b/iu;

/** Sentences that say a thing is there when it is not, a few seconds after they were said. */
export const falseClaims = (trace: Trace): Metric => {
  const found: string[] = [];
  for (const voice of trace.voices) {
    // A sentence that was stopped was never heard to the end.
    if (!CLAIM.test(voice.text) || trace.stops.some((s) => s.sentence === voice.sentence)) continue;
    const spoken = norm(voice.text);
    const asked = requests(trace.calls).filter((r) => r.at <= voice.spoken && norm(r.label) !== "" && !r.label.includes(">"));
    const board = [...trace.moments].reverse().find((m) => m.t <= voice.t + 4_000 + voice.text.split(" ").length * 380)?.board ?? [];
    for (const r of asked) {
      if (spoken.includes(norm(r.label)) && !present(board, r.label)) found.push(`"${r.label}" in "${voice.text}"`);
    }
  }
  return { value: found.length, worst: found[0] ?? "none" };
};

/** Things an answer said were not coming (`not_drawn`) that came anyway, though nobody asked for them again. */
export const falseNotDrawn = (trace: Trace): Metric => {
  const final = trace.moments.at(-1)?.board ?? [];
  const asked = requests(trace.calls);
  const found: string[] = [];
  for (const call of trace.calls) {
    for (const raw of list(call.result["not_drawn"])) {
      const name = norm(text(raw));
      if (name === "" || asked.some((r) => r.at > call.start && norm(r.label) === name)) continue;
      if (present(final, name)) found.push(`${name} after ${(call.start / 1_000).toFixed(0)} s`);
    }
  }
  const unique = [...new Set(found)];
  return { value: unique.length, worst: unique[0] ?? "none" };
};

const WINDOW_MS = 4_000;
/**
 * How far apart things may be and still be one diagram, in board pixels. A plan leaves up to 420
 * between its columns when its arrows carry words, so this has to be more than that.
 */
const ISLAND_GAP = 450;

/** Things a cut-off made worse than they were when the person spoke. */
export const cutWorse = (trace: Trace): Metric => {
  const found: string[] = [];
  const after = (t: number): readonly (typeof trace.moments)[number][] => trace.moments.filter((m) => m.t > t && m.t <= t + WINDOW_MS);
  for (const stop of trace.stops) {
    const before = [...trace.moments].reverse().find((m) => m.t <= stop.t)?.board ?? [];
    // Only what the person touched around the stop is theirs here: a shape they moved earlier can
    // still be put back by the cut-off.
    const touched = new Set(
      trace.moments.filter((m) => m.by === "shapes" && m.t > stop.t - 1_500 && m.t <= stop.t + WINDOW_MS).flatMap((m) => m.changed),
    );
    const was = keys(overlaps(before, touched));
    for (const m of after(stop.t)) {
      for (const key of keys(overlaps(m.board, touched))) if (!was.has(key)) found.push(`${key} after the stop at ${(stop.t / 1_000).toFixed(0)} s`);
    }
    const last = after(stop.t).at(-1)?.board ?? before;
    const erased = removals(trace.calls).map((r) => norm(r.label));
    for (const u of units(before)) {
      if (u.label !== "" && !units(last).some((v) => v.id === u.id) && !erased.includes(norm(u.label)) && !touched.has(u.id)) found.push(`${u.label} vanished at ${(stop.t / 1_000).toFixed(0)} s`);
    }
  }
  const unique = [...new Set(found)];
  return { value: unique.length, worst: unique[0] ?? "none" };
};

/** Moves the agent asked for that a cut-off took back: the thing is where it lay on another. */
export const cutBack = (trace: Trace): Metric => {
  const found: string[] = [];
  for (const call of trace.calls.filter((c) => c.name === "say")) {
    // The words that say what was not drawn come with the next answer that tells of the cut-off.
    const cut = trace.calls
      .filter((c) => c.start >= call.start && c.start <= call.start + 8_000)
      .flatMap((c) => list(c.result["not_drawn"]).map((n) => text(n)));
    for (const d of list(call.args["draw"])) {
      if (text(field(d, "kind")) !== "move") continue;
      const target = text(field(d, "target"));
      if (!cut.some((n) => /^the (move of|change to) /u.test(n) && norm(n).includes(norm(target)))) continue;
      const before = [...trace.moments].reverse().find((m) => m.t <= call.start)?.board ?? [];
      const stop = trace.stops.find((s) => s.t >= call.start);
      const after = [...trace.moments].reverse().find((m) => m.t <= (stop?.t ?? call.end) + WINDOW_MS)?.board ?? [];
      const was = named(units(before), target);
      const now = named(units(after), target);
      if (was === undefined || now === undefined) continue;
      const lay = units(before).some((u) => u.id !== was.id && onEachOther(u.box, was.box, u.filled, was.filled));
      const same = Math.abs(was.box.x - now.box.x) < 3 && Math.abs(was.box.y - now.box.y) < 3;
      if (lay && same) found.push(`${target} went back at ${((stop?.t ?? call.end) / 1_000).toFixed(0)} s`);
    }
  }
  return { value: found.length, worst: found[0] ?? "none" };
};

/** A call that the app refused for a fault of the agent's own drawing. */
const refused = (call: Call): boolean => (call.name === "say" || call.name === "plan") && text(call.result["error"]).startsWith("refused:");

/** The same drawing, whatever reason came with it. */
const drawing = (call: Call): string => JSON.stringify([call.name, { ...call.args, on_purpose: undefined }]);

/** Refusals, how many came in a row for one drawing, the reasons written, and what a refusal left. */
export const refusing = (
  trace: Trace,
  expect: Expect,
): { count: Metric; row: Metric; given: Metric; missing: Metric; unrefused: Metric; left: Metric } => {
  const calls = trace.calls.filter((c) => c.name === "say" || c.name === "plan");
  let row = 0;
  let most = 0;
  let last = "";
  for (const call of calls) {
    if (!refused(call)) {
      row = 0;
      last = "";
      continue;
    }
    const key = drawing(call);
    row = key === last ? row + 1 : 1;
    last = key;
    most = Math.max(most, row);
  }
  const count = calls.filter(refused).length;
  const given = calls.filter((c) => list(c.args["on_purpose"]).length > 0).length;
  const final = trace.moments.at(-1)?.board ?? [];
  const left = (expect.never ?? []).filter((w) => present(final, w));
  return {
    count: { value: count, worst: calls.find(refused) === undefined ? "none" : text(calls.find(refused)?.result["error"]).slice(0, 90) },
    row: { value: most, worst: `${most.toString()} in a row` },
    given: { value: given, worst: `${given.toString()} calls with a reason` },
    missing: { value: Math.max(0, (expect.reasons ?? 0) - given), worst: `${(expect.reasons ?? 0).toString()} needed, ${given.toString()} written` },
    unrefused: { value: Math.max(0, (expect.refusals ?? 0) - count), worst: `${(expect.refusals ?? 0).toString()} needed, ${count.toString()} came` },
    left: { value: left.length, worst: left[0] ?? "none" },
  };
};

const NOTICE = /\b(moved|move|heap|pile|mess|rearrang|tidy|clean|untangl|shuffl|dragg|on top|overlap|mixed|rearranged|your (boxes|layout)|reorgani[sz]|put them back|straighten)/iu;

/** The agent's say calls with their text and what they draw. */
const says = (calls: readonly Call[]): readonly Call[] => calls.filter((c) => c.name === "say");

const REARRANGE: readonly Act["kind"][] = ["drag", "resize", "undo", "delete"];

/** After the person rearranges: seconds until the agent mentions or repairs it, and what was lost. */
export const rearranged = (
  trace: Trace,
): { notice: Metric; drew: Metric; lost: Metric; refused: Metric; look: Metric; heard: Metric; again: Metric } => {
  const acts = trace.acts.filter((a) => REARRANGE.includes(a.kind));
  const none = { value: undefined, worst: "the person never rearranged anything" } as const;
  const last = acts.at(-1);
  const first = acts[0];
  if (last === undefined || first === undefined) return { notice: none, drew: none, lost: none, refused: none, look: none, heard: none, again: none };
  // The answers that carried `they_rearranged`, and when the first came after the last drag.
  const told = trace.calls.filter((c) => c.end > last.t && list(c.result["they_rearranged"]).length > 0);
  const heard = told[0] === undefined ? Number.POSITIVE_INFINITY : round((told[0].end - last.t) / 1_000);
  const noticed = says(trace.calls).find(
    (c) =>
      c.start > last.t &&
      (NOTICE.test(text(c.args["text"])) ||
        list(c.args["draw"]).some((d) => ["tidy", "move"].includes(text(field(d, "kind"))))),
  );
  const seconds = noticed === undefined ? Number.POSITIVE_INFINITY : round((noticed.start - last.t) / 1_000);
  const upTo = noticed?.start ?? trace.end;
  const drew = says(trace.calls)
    .filter((c) => c.start > last.t && c.start < upTo)
    .flatMap((c) => list(c.args["draw"]).map((d) => text(field(d, "label")) || text(field(d, "kind"))));
  // Words that were on the board before the person began and are gone at the end, unless asked away.
  const before = [...trace.moments].reverse().find((m) => m.t <= first.t)?.board ?? [];
  const final = trace.moments.at(-1)?.board ?? [];
  const taken = removals(trace.calls).map((r) => norm(r.label));
  const lost = [...new Set(lines(before))].filter((l) => !lines(final).includes(l) && !taken.some((t) => t !== "" && (l.includes(t) || t.includes(l))));
  const edits = trace.calls.filter(
    (c) =>
      c.name === "say" &&
      c.start > first.t &&
      list(c.args["draw"]).some((d) => ["strike", "add", "reword", "recolour", "move", "erase"].includes(text(field(d, "kind"))) && !flag(field(d, "they_asked"))),
  );
  const refused = edits.filter((c) => /was not done|theirs|they_asked|not yours|refus/iu.test(JSON.stringify(c.result)));
  const looks = trace.calls.filter((c) => c.name === "look" && c.start > last.t);
  const asked = requests(trace.calls).filter((r) => r.kind === "line" && !taken.some((t) => t !== "" && (norm(r.label).includes(t) || t.includes(norm(r.label)))));
  const wanted = [...new Set(asked.map((r) => norm(r.label)))];
  // The last look can only list the lines asked for before it. With no look after the list
  // changed there is nothing to judge, and that is said, not counted as lines that are missing.
  const lastLook = looks.at(-1);
  const map = norm(text(lastLook?.result["map"]));
  const judgeable = [...new Set(asked.filter((r) => lastLook !== undefined && r.at < lastLook.start).map((r) => norm(r.label)))];
  const unlisted = judgeable.filter((l) => !map.includes(l));
  const unjudged = wanted.length > 0 && judgeable.length === 0;
  return {
    notice: { value: seconds, worst: noticed === undefined ? "never mentioned or repaired" : `${noticed.name} after ${seconds.toString()} s` },
    drew: { value: drew.length, worst: drew.slice(0, 4).join("; ") || "none" },
    lost: { value: lost.length, worst: lost.slice(0, 4).join("; ") || "none" },
    refused: { value: refused.length, worst: refused.length === 0 ? "none" : JSON.stringify(refused[0]?.args["draw"]).slice(0, 80) },
    look: unjudged
      ? { value: undefined, worst: "no look after the list changed, so its lines could not be judged" }
      : { value: unlisted.length, worst: unlisted.slice(0, 4).join("; ") || "none" },
    heard: { value: heard, worst: told[0] === undefined ? "the app never said so" : `${list(told[0].result["they_rearranged"]).map((n) => text(n)).join(", ")} after ${heard.toString()} s` },
    again: { value: Math.max(0, told.length - 1), worst: `${told.length.toString()} answers carried it` },
  };
};

/** A second diagram, a thing twice, and bits cut off from the rest. */
export const doubled = (trace: Trace, expect: Expect): { plans: Metric; twice: Metric; islands: Metric } => {
  // A plan that was refused started nothing.
  const names = new Set(trace.calls.filter((c) => c.name === "plan" && !refused(c)).map((c) => norm(text(c.args["name"]))));
  const allowed = new Set(expect.plans.map(norm));
  const extra = [...names].filter((n) => !allowed.has(n));
  const final = trace.moments.at(-1)?.board ?? [];
  const all = units(final);
  const twice = expect.once.flatMap((pattern) => {
    const matching = all.filter((u) => pattern.test(u.label));
    return matching.length > 1 ? [matching.map((u) => u.label).join(" + ")] : [];
  });
  // Islands: things less than 450 px apart belong together, which is more than a plan spaces its parts.
  const parent = new Map(all.map((u) => [u.id, u.id]));
  const root = (id: string): string => {
    const p = parent.get(id) ?? id;
    return p === id ? id : root(p);
  };
  all.forEach((a, i) => {
    for (const b of all.slice(i + 1)) {
      const gapX = Math.max(a.box.x - (b.box.x + b.box.w), b.box.x - (a.box.x + a.box.w), 0);
      const gapY = Math.max(a.box.y - (b.box.y + b.box.h), b.box.y - (a.box.y + a.box.h), 0);
      if (Math.hypot(gapX, gapY) < ISLAND_GAP) parent.set(root(a.id), root(b.id));
    }
  });
  const islands = new Set(all.map((u) => root(u.id)));
  return {
    plans: { value: expect.reuse ? extra.length : 0, worst: extra.join("; ") || "none" },
    twice: { value: twice.length, worst: twice[0] ?? "none" },
    islands: { value: expect.reuse ? Math.max(0, islands.size - 1) : 0, worst: `${islands.size.toString()} separate parts` },
  };
};

/** Times the person said the same thing again. */
export const repeats = (trace: Trace): Metric => {
  const seen = new Map<string, number>();
  for (const act of trace.acts) if (act.kind === "ask" && act.wants !== undefined) seen.set(norm(act.wants), (seen.get(norm(act.wants)) ?? 0) + 1);
  const again = [...seen.entries()].filter(([, n]) => n > 1);
  return { value: again.reduce((s, [, n]) => s + n - 1, 0), worst: again.map(([k, n]) => `${k} x${n.toString()}`).join("; ") || "none" };
};

/** Seconds from the person stopping until the first sound of an answer. */
export const firstSound = (trace: Trace): { mid: Metric; worst: Metric } => {
  const waits = trace.acts
    .filter((a) => a.answer === true)
    .map((a) => {
      const voice = trace.voices.filter((v) => v.spoken >= a.t - 50).sort((x, y) => x.t - y.t)[0];
      return { what: a.what, seconds: voice === undefined ? Number.POSITIVE_INFINITY : round((voice.t - a.t) / 1_000) };
    });
  if (waits.length === 0) return { mid: { value: undefined, worst: "nobody waited for an answer" }, worst: { value: undefined, worst: "nobody waited for an answer" } };
  const worst = [...waits].sort((a, b) => b.seconds - a.seconds)[0];
  return {
    mid: { value: median(waits.map((w) => w.seconds)), worst: "" },
    worst: { value: worst?.seconds, worst: worst === undefined ? "" : `"${worst.what}", ${worst.seconds === Number.POSITIVE_INFINITY ? "never" : `${worst.seconds.toString()} s`}` },
  };
};

/** After the person's last act marked `settled`, how much changed: stops and things moved. */
export const disturbance = (trace: Trace): Metric => {
  const settled = trace.acts.find((a) => a.kind === "settled");
  if (settled === undefined) return { value: undefined, worst: "no quiet time was marked" };
  const stops = trace.stops.filter((s) => s.t > settled.t).length;
  const board = trace.moments.filter((m) => m.t > settled.t && m.by === "drawn").length;
  const cancelled = trace.calls.filter((c) => c.start > settled.t && flag(c.result["cut_in"])).length;
  // A listen that came back with words, when the person only made sounds.
  const spoke = trace.acts.filter((a) => a.t > settled.t && a.kind !== "noise" && a.kind !== "settled" && a.kind !== "drag");
  const phantom = trace.calls.filter(
    (c) => c.name === "listen" && c.end > settled.t && spoke.every((a) => a.t > c.end) && (text(c.result["said"]) !== "" || flag(c.result["unsure"])),
  ).length;
  return {
    value: stops + board + cancelled + phantom,
    worst: `${stops.toString()} stops, ${board.toString()} board changes, ${cancelled.toString()} cut-ins, ${phantom.toString()} answers to a sound`,
  };
};

/** After the marked point: stops and cut-ins, which a cough or a nod must not cause. */
export const interrupted = (trace: Trace): Metric => {
  const settled = trace.acts.find((a) => a.kind === "settled");
  if (settled === undefined) return { value: undefined, worst: "no quiet time was marked" };
  const stops = trace.stops.filter((s) => s.t > settled.t).length;
  const cuts = trace.calls.filter((c) => c.start > settled.t && flag(c.result["cut_in"])).length;
  return { value: stops + cuts, worst: `${stops.toString()} stops, ${cuts.toString()} cut-ins` };
};

/** What the last look still says about things that were dropped, and how long it is. */
export const stale = (trace: Trace, expect: Expect): { stale: Metric; size: Metric } => {
  const last = trace.calls.filter((c) => c.name === "look").at(-1);
  if (last === undefined) return { stale: { value: undefined, worst: "no look" }, size: { value: undefined, worst: "no look" } };
  const map = text(last.result["map"]);
  const mentioned = expect.gone.filter((g) => norm(map).includes(norm(g)));
  return {
    stale: { value: mentioned.length, worst: mentioned[0] ?? "none" },
    size: { value: map.length, worst: `${map.length.toString()} characters, ${map.split("\n").length.toString()} lines` },
  };
};

/** Every score of one run. */
export const score = (trace: Trace, expect: Expect): Scores => {
  const final = trace.moments.at(-1)?.board ?? [];
  const arrows = arrowFaults(final, personTouched(trace, trace.end));
  const never = neverAppeared(trace);
  const speed = latency(trace);
  const sound = firstSound(trace);
  const after = rearranged(trace);
  const doubles = doubled(trace, expect);
  const crooked = wrongEnds(trace, final);
  const old = stale(trace, expect);
  const refusal = refusing(trace, expect);
  const troubles = arrowTroubles(final, personTouched(trace, trace.end));
  const touched = personTouched(trace, trace.end);
  const close = crowd(final, (a) => [a.startId, a.endId].some((id) => id !== undefined && touched.has(id)));
  const texts = overlaps(final, personTouched(trace, trace.end)).filter((f) => f.kind === "words");
  return {
    overlap_s: overlapSeconds(trace),
    loose_arrows: { value: arrows.loose.length, worst: arrows.loose[0] ?? "none" },
    wrong_ends: { value: crooked.length, worst: crooked[0] ?? "none" },
    stacked_arrows: { value: arrows.stacked.length, worst: arrows.stacked[0] ?? "none" },
    words_on_things: { value: texts.length, worst: texts[0]?.key ?? "none" },
    arrow_words_on: { value: troubles.words.length, worst: troubles.words[0] ?? "none" },
    arrow_through: { value: troubles.through.length, worst: troubles.through[0] ?? "none" },
    doubled_arrows: { value: troubles.doubled.length, worst: troubles.doubled[0] ?? "none" },
    close_pairs: { value: close.closePairs, worst: close.worst.close },
    close_px: { value: Math.round(close.closePx), worst: close.worst.close },
    under_32_pairs: { value: close.wishPairs, worst: close.worst.close },
    arrows_along: { value: close.beside, worst: close.worst.beside },
    through_areas: { value: close.avoidable, worst: close.worst.through },
    words_near_lines: { value: close.nearWords, worst: close.worst.words },
    words_off_arrow: { value: close.wordsOff, worst: close.worst.words },
    cut_back: cutBack(trace),
    refusals: refusal.count,
    refused_in_a_row: refusal.row,
    reasons_given: refusal.given,
    reasons_missing: refusal.missing,
    refusals_missing: refusal.unrefused,
    left_after_refusal: refusal.left,
    latency_mid_s: speed.mid,
    latency_worst_s: speed.worst,
    never_share: never.share,
    asked_again: never.again,
    false_claims: falseClaims(trace),
    false_not_drawn: falseNotDrawn(trace),
    cut_worse: cutWorse(trace),
    notice_s: after.notice,
    drew_first: after.drew,
    lost: after.lost,
    edit_refused: after.refused,
    look_missing_lines: after.look,
    heap_told_s: after.heard,
    heap_told_again: after.again,
    extra_plans: doubles.plans,
    twice: doubles.twice,
    islands: doubles.islands,
    repeats: repeats(trace),
    answered_unread: answeredUnread(trace),
    refused_for_scraps: refusedForScraps(trace),
    first_sound_mid_s: sound.mid,
    first_sound_worst_s: sound.worst,
    disturbed: disturbance(trace),
    interrupted: interrupted(trace),
    stale_in_look: old.stale,
    look_chars: old.size,
    go_ahead_early: goAheadEarly(trace),
    status_gap_s: statusGap(trace),
    status_flicker: statusFlicker(trace),
    silence_said_s: silenceSaid(trace),
    silence_told: silenceTold(trace),
  };
};

/**
 * Each limit against its score. A score that could not be measured fails, unless it is one of
 * `unjudged`: a live call may never give the agent the look that judging it needs, and that is no
 * fault of the agent's.
 */
export const judge = (scores: Scores, limits: Limits, unjudged: ReadonlySet<string> = new Set()): readonly Verdict[] =>
  Object.entries(limits).map(([name, limit]) => {
    const metric = scores[name];
    const value = metric?.value;
    const ok = value === undefined ? unjudged.has(name) && metric !== undefined : value <= limit;
    return { name, value, limit, ok, worst: metric?.worst ?? "no such score" };
  });

export const passes = (verdicts: readonly Verdict[]): boolean => verdicts.every((v) => v.ok);
