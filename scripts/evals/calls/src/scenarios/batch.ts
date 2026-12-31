// Faults that live calls showed (the `live-` names): things the agent sends before it can have read
// what the person said.

import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { sleep } from "../run.ts";
import { opening, patiently } from "./common.ts";

export const sentTogether: Scenario = {
  name: "says-sent-before-the-words-are-read",
  covers: ["live-8"],
  about:
    "The person asks where the queue is. The agent wrote two `say`s and a `listen` before it saw any answer, and they arrive one after the other. The first comes back with the words, the second must come back as a cut-in too, and the listen must end at once asking for an answer.",
  expect: NOTHING,
  // Written before the first run: no say that was written before the words is queued, and the person
  // gets a sound within 9 s of stopping.
  limits: { answered_unread: 0, first_sound_worst_s: 9, latency_worst_s: 20, never_share: 0 },
  async play(run) {
    await opening(run, "Let's sketch an upload flow.");
    await run.tool("say", { text: "Sure, go on." });
    await patiently(run);
    // The agent wrote its calls just as the person finished, so the words came after them.
    await run.speak({ pieces: ["Where is the queue?"], kind: "ask", wants: "Queue", answer: true, length: 1_400 });
    // The app has their words by now, and is waiting out the end of the remark.
    await sleep(200);
    // As the harness runs a batch of calls: one after the other, each started when the one before
    // came back, though the model wrote all of them before it saw any answer.
    const first = await run.tool("say", { text: "Not there yet.", draw: [{ kind: "box", label: "Queue", colour: "yellow" }] });
    const second = await run.tool("say", { text: "What should the queue connect to?" });
    const third = await run.listen(15_000);
    const reminded = typeof third?.["answer_first"] === "string" || typeof third?.["said"] === "string";
    if (first["cut_in"] === true && second["cut_in"] === true && reminded) {
      // The fastest real answer to words seen on a call took 1.3 s.
      await sleep(1_300);
      await run.tool("say", { text: "The queue goes right after the server." });
    }
    await run.until(() => run.has("Queue"), 20_000);
    await sleep(3_000);
  },
};
