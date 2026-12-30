// What a scripted person does in a live call: speak, wait to see whether it came, and ask again
// the way a person does, because what is on the board says so and not because a timer ran out.

import { sleep } from "../run.ts";
import type { Run } from "../run.ts";

/** Waits for the agent to say its first word. */
export const greeted = (run: Run): Promise<boolean> => run.until(() => run.control.speech.some((e) => e.ev === "speak"), 150_000);

/** Waits until the agent has been quiet for `ms`, or the time is up. */
export const quiet = async (run: Run, ms = 4_000, most = 120_000): Promise<void> => {
  const stop = Date.now() + most;
  await sleep(500);
  while (run.agentBusy(ms) && Date.now() < stop) await sleep(250);
};

export interface Ask {
  /** What the person says. */
  readonly say: string;
  /** What should be on the board because of it. */
  readonly wants?: string;
  /** How long a thing may be missing, after the agent has gone quiet, before the person asks where it is. */
  readonly patience?: number;
  readonly again?: number;
}

/** Asks for something, and asks where it is when it does not come. */
export const ask = async (run: Run, what: Ask): Promise<void> => {
  await run.speak({ pieces: [what.say], kind: "ask", answer: true, length: 1_600, ...(what.wants === undefined ? {} : { wants: what.wants }) });
  await answered(run);
  const wants = what.wants;
  if (wants === undefined) {
    await quiet(run);
    return;
  }
  for (let again = 0; again <= (what.again ?? 2); again += 1) {
    await quiet(run, what.patience ?? 8_000);
    if (run.has(wants)) break;
    if (again === (what.again ?? 2)) break;
    await run.speak({ pieces: [`Where is the ${(wants.split("|")[0] ?? wants).split(">").at(-1) ?? wants}?`], kind: "ask", wants, answer: true, length: 1_200 });
  }
  await quiet(run, 3_000);
};

/** Waits for the first sound of an answer to what the person said last, or a minute. */
export const answered = async (run: Run, ms = 60_000): Promise<boolean> => {
  const from = Date.now() - 2_000;
  return run.until(() => run.control.speech.some((e) => e.ev === "voice" && e.at >= from), ms);
};

/** A word or two, as speech to text may hear it. */
export const aside = async (run: Run, words: string, sure = true): Promise<void> => {
  await run.speak({ pieces: [words], sure, kind: "talk", length: 600 });
};
