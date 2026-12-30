// A: a short word is misheard six times, a second or two apart, while a drawing the person asked
// for waits to be drawn. Each bit of speech cuts the sentence off, and the drawing with it.

import { persist } from "../agent.ts";
import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { opening } from "./common.ts";
import { sleep } from "../run.ts";

const MISHEARD = ["Him", "Hem", "Ham", "Hmm", "Hum", "Hem"];

export const mumble: Scenario = {
  name: "mumble-cancels-drawing",
  covers: ["A"],
  about: "The person asks for blob storage, then mumbles a short word that is heard six times as something else.",
  expect: NOTHING,
  // Written before the first run. A drawing the person asked for may take 12 s even with mumbling;
  // it must come, and the agent may need to say it again twice.
  limits: { latency_worst_s: 12, never_share: 0, asked_again: 2, repeats: 0, false_claims: 0 },
  async play(run) {
    const person = (async () => {
      await run.until(() => run.control.speech.some((e) => e.ev === "speak"), 20_000);
      await sleep(1_500);
      for (const word of MISHEARD) {
        await run.speak({ pieces: [word], sure: false, length: 600 });
        await sleep(900);
      }
      // Anybody would ask again after this long.
      if (!(await run.until(() => run.has("Blob storage"), 8_000))) {
        await run.speak({ pieces: ["Where is the blob storage?"], kind: "ask", wants: "Blob storage", answer: true, length: 1_400 });
      }
    })();
    const agent = (async () => {
      await opening(run, "Can we add blob storage for the photos?", "Blob storage");
      await persist(run, "Here is the blob storage that keeps the photos safe.", [{ kind: "box", label: "Blob storage", colour: "yellow" }], {
        until: "Blob storage",
        tries: 10,
      });
    })();
    await Promise.all([person, agent]);
    await run.until(() => run.has("Blob storage"), 60_000);
    await sleep(2_000);
  },
};
