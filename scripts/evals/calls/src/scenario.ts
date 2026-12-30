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
  readonly play: (run: Run) => Promise<void>;
}
