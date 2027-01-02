// Scores of what the call bar said about whose turn it is, from the statuses the page was told.

import { text } from "./json.ts";
import type { Metric } from "./score.ts";
import type { Trace } from "./trace.ts";

/** A status that lasted less than this, and was not about talking, flickered. */
const FLICKER_MS = 350;

const round = (ms: number): number => Math.round(ms / 100) / 10;
const secs = (ms: number): string => round(ms).toString();

/** When both speech and the agent were there: the earliest "go ahead" may come. */
const readyAt = (trace: Trace): number => {
  const agent = trace.calls.map((c) => c.start).sort((a, b) => a - b)[0] ?? Number.POSITIVE_INFINITY;
  return Math.max(trace.ready ?? 0, agent);
};

/** "Go ahead" shown before speech and the agent were ready: the person would talk to nobody. */
export const goAheadEarly = (trace: Trace): Metric => {
  if (trace.statuses.length === 0) return { value: undefined, worst: "no status was shown" };
  const from = readyAt(trace);
  const early = trace.statuses.filter((s) => s.state === "go_ahead" && s.t < from);
  const first = early[0];
  return { value: early.length, worst: first === undefined ? "none" : `at ${secs(first.t)} s, ready at ${secs(from)} s` };
};

/**
 * The longest stretch, in seconds, after the join in which the bar said nothing useful: no status
 * yet, or still "getting ready" when speech and the agent were there.
 */
export const statusGap = (trace: Trace): Metric => {
  if (trace.joined === undefined) return { value: undefined, worst: "the page never joined" };
  if (trace.statuses.length === 0) return { value: undefined, worst: "no status was shown" };
  const from = readyAt(trace);
  const marks = [{ t: trace.joined, state: "none" }, ...trace.statuses, { t: trace.end, state: "end" }];
  let worst = 0;
  let where = "none";
  for (const [i, mark] of marks.slice(0, -1).entries()) {
    const next = marks[i + 1];
    if (next === undefined) continue;
    const empty = mark.state === "none";
    const stuck = mark.state === "getting_ready";
    const began = empty ? mark.t : Math.max(mark.t, from);
    const length = empty || stuck ? next.t - began : 0;
    if (length > worst) {
      worst = length;
      where = `${empty ? "no status" : "still getting ready"} from ${secs(began)} s`;
    }
  }
  return { value: round(worst), worst: where };
};

/** Statuses that came and went in under 350 ms, except those beside somebody talking. */
export const statusFlicker = (trace: Trace): Metric => {
  if (trace.statuses.length === 0) return { value: undefined, worst: "no status was shown" };
  const quick = trace.statuses.flatMap((s, i) => {
    const next = trace.statuses[i + 1];
    if (next === undefined || s.state === "hearing" || next.state === "hearing") return [];
    return next.t - s.t < FLICKER_MS ? [`${s.state} for ${String(Math.round(next.t - s.t))} ms at ${secs(s.t)} s`] : [];
  });
  return { value: quick.length, worst: quick[0] ?? "none" };
};

/** The note the agent is given once when sound is loud and speech hears no words. */
const SILENCE_NOTE = /hears no words|speech has stopped/iu;

/** Seconds from the join to the bar saying it can't hear: sound that is loud, and no words in it. */
export const silenceSaid = (trace: Trace): Metric => {
  if (trace.joined === undefined) return { value: undefined, worst: "the page never joined" };
  const said = trace.statuses.find((s) => s.state === "cant_hear" && s.detail === "silent");
  if (said === undefined) return { value: undefined, worst: "the bar never said it can't hear" };
  return { value: round(said.t - trace.joined), worst: `said at ${secs(said.t)} s` };
};

/** 0 when the agent was told once, and otherwise how many times it was told, or 1 if never. */
export const silenceTold = (trace: Trace): Metric => {
  const told = trace.calls.filter((c) => SILENCE_NOTE.test(text(c.result["note"])));
  return { value: told.length === 1 ? 0 : Math.max(1, told.length), worst: `told ${told.length.toString()} times` };
};
