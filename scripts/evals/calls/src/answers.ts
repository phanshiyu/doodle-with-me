// Scores about answering the person's words in time.

import { flag, text } from "./json.ts";
import type { Metric } from "./score.ts";
import type { Trace } from "./trace.ts";

/** The app counts a `say` that comes this soon after the words went out as written before them. */
const READ_MS = 800;

/**
 * `say` calls that were queued although the agent could not have read the person's words when it
 * wrote them: one began while a `say` or `look` was still waiting for them, or less than 800 ms
 * after they came back with it. Such a `say` is no answer to them. It must come back as a cut-in.
 */
export const answeredUnread = (trace: Trace): Metric => {
  const found: string[] = [];
  // Words that came back with a `listen` were asked for: nothing was written before them.
  const handing = trace.calls.filter((c) => c.name !== "listen" && text(c.result["said"]) !== "");
  for (const call of trace.calls) {
    if (call.name !== "say" || !flag(call.result["queued"])) continue;
    const before = handing.find((h) => h !== call && h.start <= call.start && call.start < h.end + READ_MS);
    if (before !== undefined) found.push(`"${text(call.args["text"]).slice(0, 40)}" at ${(call.start / 1_000).toFixed(1)} s, words went out at ${(before.end / 1_000).toFixed(1)} s`);
  }
  return { value: found.length, worst: found[0] ?? "none" };
};

/**
 * `say` calls that came back as a cut-in for words speech was not sure of. A few such words are
 * no reason to refuse a sentence: it is queued, and the words wait for the next `listen`.
 */
export const refusedForScraps = (trace: Trace): Metric => {
  const found = trace.calls.filter((c) => c.name === "say" && flag(c.result["cut_in"]) && flag(c.result["unsure"]));
  const first = found[0];
  return { value: found.length, worst: first === undefined ? "none" : `"${text(first.result["said"])}" at ${(first.start / 1_000).toFixed(1)} s` };
};
