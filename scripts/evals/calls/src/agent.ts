// The scripted agent: it does what the tool descriptions tell an agent to do, no more and no less.

import { type Obj, flag, list, text } from "./json.ts";
import type { Run } from "./run.ts";
import { sleep } from "./run.ts";

export type Draw = Readonly<Record<string, unknown>>;

/** `listen`, but not for ever: the answer, or nothing when nobody spoke in time. */
export const listenFor = (run: Run, ms: number): Promise<Obj | undefined> => run.listen(ms);

export const cutIn = (result: Obj | undefined): boolean => flag(result?.["cut_in"]);

/** What the person said that came back with a result. */
export const saidIn = (result: Obj | undefined): string => text(result?.["said"]);

export interface Persist {
  /** Words that must be on the board for the agent to stop asking. */
  readonly until: string;
  /** How many times it says it again before it gives up. */
  readonly tries?: number;
  /** How long it waits for the drawing after each try, in ms. */
  readonly wait?: number;
  readonly onWords?: (said: string) => void;
}

/**
 * Says a sentence with a drawing, and says it again when it was cut off, as the tools tell it to:
 * listen for what was said, then finish what it hadn't.
 */
export const persist = async (run: Run, sentence: string, draw: readonly Draw[], how: Persist): Promise<number> => {
  const wait = how.wait ?? 6_000;
  let tries = 0;
  for (; tries < (how.tries ?? 12); tries += 1) {
    const result = await run.tool("say", { text: sentence, draw });
    if (!cutIn(result) && (await run.until(() => run.has(how.until), wait))) return tries;
    if (cutIn(result)) how.onWords?.(saidIn(result));
    // Reading words and writing the next call takes a model longer than this; the app counts a
    // `say` that comes sooner as written before the words.
    if (saidIn(result) !== "") await sleep(1_300);
    // Whoever spoke is dealt with: listen takes their words, then it goes on.
    const heard = await listenFor(run, 2_500);
    if (heard !== undefined) how.onWords?.(saidIn(heard));
    if (run.has(how.until)) return tries;
  }
  return tries;
};

export const draws = (result: Obj): readonly Obj[] => list(result["draw"]).flatMap((d) => (typeof d === "object" && d !== null ? [Object.fromEntries(Object.entries(d))] : []));
