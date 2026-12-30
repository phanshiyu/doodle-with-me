// A: talking stops the voice, not the drawing. The person speaks over a sentence that draws
// something. If what they say is no objection, the drawing is made anyway, without a word. If it
// is an objection, nothing of it is drawn. The words and the names are made up for this eval.

import { sleep } from "../run.ts";
import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";

const LONG = "A cache sits in front of the database, so that the same rows are not read again and again, even when a thousand people ask for them in one minute.";

/** The agent says the sentence and draws the cache when it names it; then it listens, as the tools say. */
const sayIt = async (run: Parameters<Scenario["play"]>[0]): Promise<void> => {
  await run.tool("say", { text: LONG, draw: [{ kind: "box", label: "Cache", colour: "yellow", on_word: "minute" }] });
  await run.until(() => run.control.speech.some((e) => e.ev === "voice"), 15_000);
  await sleep(1_200);
};

export const remarkIsNoObjection: Scenario = {
  name: "remark-is-no-objection",
  covers: ["A"],
  about: "The person says 'No problem, that sounds good, go on' over a sentence that draws a cache. It begins like an objection and is none: the cache is drawn without a word, and the agent is not told that it wasn't.",
  expect: NOTHING,
  // Written before the first run: the cache comes within 6 s of the remark, nobody has to ask for it
  // again, and no answer says it will not be drawn when it comes.
  limits: { latency_worst_s: 6, never_share: 0, asked_again: 0, false_not_drawn: 0, false_claims: 0 },
  async play(run) {
    await sayIt(run);
    const listening = run.listen(25_000);
    await run.speak({ pieces: ["No problem, that sounds good, go on."], kind: "agree", wants: "Cache", answer: true, length: 1_800 });
    await listening;
    await run.until(() => run.has("Cache"), 20_000);
    await sleep(2_000);
  },
};

export const objectionRightAfterACutoff: Scenario = {
  name: "objection-right-after-a-cutoff",
  covers: ["A"],
  about: "The person cuts in on the same sentence with 'No, wait, not a cache': an objection. The cache is not drawn, and the agent is told it is not coming.",
  expect: { ...NOTHING, never: ["Cache"] },
  // Written before the first run: nothing of the cache is on the board in the end, and no answer
  // promises it.
  limits: { left_after_refusal: 0, false_not_drawn: 0 },
  async play(run) {
    await sayIt(run);
    const listening = run.listen(25_000);
    await run.speak({ pieces: ["No, wait, not a cache."], kind: "talk", answer: true, length: 1_600 });
    await listening;
    await run.tool("say", { text: "All right, no cache." });
    await sleep(4_000);
  },
};
