// What a replay scenario is. Its limits are written down here, before it is run, and are never
// changed to fit a result.

import type { Run } from "./run.ts";
import type { Expect, Limits } from "./score.ts";

export interface Scenario {
  readonly name: string;
  /** Which of the faults of a real call it is meant to reproduce (A to G), or `trap`. */
  readonly covers: readonly string[];
  readonly about: string;
  readonly expect: Expect;
  /** The most each score may be for the scenario to pass. A score that is missing fails. */
  readonly limits: Limits;
  /** How long the stand-in speech takes to load, in ms. Quick when left out. */
  readonly loadingMs?: number;
  /** What the page's microphone hears. Silence when left out. */
  readonly sound?: "loud";
  readonly play: (run: Run) => Promise<void>;
}

/**
 * What every scenario's status must keep to, written before the first run (beta 14): "go ahead"
 * never comes before speech and the agent are ready, no stretch of more than 2 s after the join
 * without a status that says something, and no status (but hearing) gone in under 350 ms.
 */
export const TURN: Limits = {
  go_ahead_early: 0,
  status_gap_s: 2,
  status_flicker: 0,
};

/**
 * What every scenario's board must keep to for lines, written before the scores were first run
 * (beta 12): no two arrows under 24 px for 40 px or more, no arrow along a thing or the border of
 * an area, none through an area it has no part in where a way round is not much longer, and no
 * words within 8 px of another line or a thing. The wish of 32 px is judged on its own, as a
 * share of the arrows, by the app's diagram eval.
 */
export const LINES: Limits = {
  close_pairs: 0,
  close_px: 0,
  arrows_along: 0,
  through_areas: 0,
  words_near_lines: 0,
  words_off_arrow: 0,
};
