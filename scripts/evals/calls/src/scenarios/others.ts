// A polite call to compare with, the cut-off that puts a thing back (C), a list dragged while it is
// still being spoken (E), and the traps: where the right result is that nothing changes.

import { persist } from "../agent.ts";
import { sleep } from "../run.ts";
import type { Run } from "../run.ts";
import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { opening, patiently } from "./common.ts";

const LONG = "Storage keeps every uploaded file safe, so that nobody ever loses a photo, even when a server falls over in the night.";

export const polite: Scenario = {
  name: "polite-baseline",
  covers: [],
  about: "A person who waits their turn, never cuts in, never drags: the kind of call the first scripted tests were.",
  expect: NOTHING,
  // Written before the first run: everything is right, and fast.
  limits: { latency_worst_s: 12, never_share: 0, asked_again: 0, repeats: 0, overlap_s: 1, loose_arrows: 0, stacked_arrows: 0, words_on_things: 0, false_claims: 0, first_sound_worst_s: 6 },
  async play(run) {
    await opening(run, "Let's sketch an upload flow. Start with the server.", "Server");
    await persist(run, "A server takes the uploads.", [{ kind: "box", label: "Server", colour: "blue" }], { until: "Server" });
    await patiently(run);
    const listening = run.listen(20_000);
    await run.speak({ pieces: ["Add a database after it."], kind: "ask", wants: "Database", answer: true, length: 1_400 });
    await listening;
    await run.tool("say", {
      text: "The database keeps a row for each upload.",
      draw: [
        { kind: "box", label: "Database", colour: "yellow", right_of: "Server" },
        { kind: "arrow", from: "Server", to: "Database", label: "rows" },
      ],
    });
    await run.until(() => run.has("Server>Database"), 20_000);
    await patiently(run);
  },
};

export const putBack: Scenario = {
  name: "cutoff-puts-the-thing-back",
  covers: ["C"],
  about: "A box lies on the server. The person asks the agent to move it away. It moves, the person speaks, and the cut-off must not put it back.",
  expect: NOTHING,
  // Written before the first run: nothing is worse after the cut-off than it was just before.
  limits: { cut_worse: 0, overlap_s: 8 },
  async play(run) {
    await run.tool("say", { text: "A server.", draw: [{ kind: "box", label: "Server", colour: "blue" }] });
    await run.tool("say", { text: "And storage.", draw: [{ kind: "box", label: "Storage", colour: "yellow", right_of: "Server" }] });
    await run.until(() => run.has("Storage"), 20_000);
    await patiently(run, 1_500);
    const server = run.person.where("Server");
    const storage = run.person.where("Storage");
    if (server === undefined || storage === undefined) return;
    await run.person.drag("Storage", server.x - storage.x, server.y - storage.y);
    run.act({ kind: "drag", what: "dragged Storage onto the Server", ids: run.person.idsOf("Storage") });
    await sleep(1_000);
    const listening = run.listen(20_000);
    await run.speak({ pieces: ["Move the storage off the server."], kind: "ask", answer: true, length: 1_500 });
    await listening;
    await run.tool("say", {
      text: LONG,
      draw: [{ kind: "move", target: "Storage", right_of: "Server", they_asked: true }],
    });
    // Once it has moved away, the person speaks.
    const start = run.person.where("Storage");
    await run.until(() => Math.abs((run.person.where("Storage")?.x ?? 0) - (start?.x ?? 0)) > 60, 15_000);
    await sleep(700);
    await run.speak({ pieces: ["No, wait."], kind: "talk", answer: true, length: 600 });
    await sleep(3_000);
    await run.tool("listen", {});
    await run.tool("say", { text: "All right." });
    await sleep(4_000);
  },
};

export const listDragged: Scenario = {
  name: "list-dragged-while-spoken",
  covers: ["E"],
  about: "A list of five lines is spoken and drawn a line at a time. The person drags it after two lines. All five must end up on it.",
  expect: NOTHING,
  // Written before the first run: every line the agent asked for is on the list in the end.
  limits: { never_share: 0, lost: 0 },
  async play(run) {
    await run.tool("say", {
      text: "An upload must be fast, and then it must be cheap, and then it must be safe, and then private, and last of all simple.",
      draw: [{ kind: "list", label: "Must be", lines: ["fast", "cheap", "safe", "private", "simple"] }],
    });
    await run.until(() => run.has("fast"), 20_000);
    await sleep(500);
    await run.person.drag("Must be", 250, 150);
    run.act({ kind: "drag", what: "dragged the list", ids: run.person.idsOf("Must be") });
    await run.until(() => run.has("simple"), 25_000);
    await patiently(run, 2_000);
  },
};

/** A drawing that takes a while to be said, so that something can happen in the middle. */
const slowDrawing = async (run: Run, label: string): Promise<void> => {
  await run.tool("say", { text: `${LONG} That is the ${label}.`, draw: [{ kind: "box", label, colour: "yellow", on_word: "night" }] });
};

export const cough: Scenario = {
  name: "trap-cough",
  covers: ["trap"],
  about: "A cough in the middle of a sentence that draws a box. The right result is that nothing changes: no stop, the box comes.",
  expect: NOTHING,
  // Written before the first run: the box comes, nothing is stopped or cut off.
  limits: { never_share: 0, interrupted: 0, false_claims: 0 },
  async play(run) {
    await slowDrawing(run, "Storage");
    await run.until(() => run.control.speech.some((e) => e.ev === "voice"), 15_000);
    await sleep(1_500);
    run.act({ kind: "settled", what: "from here nothing should change" });
    await run.noise(500);
    await run.until(() => run.has("Storage"), 20_000);
    await patiently(run, 2_000);
  },
};

export const nod: Scenario = {
  name: "trap-nod",
  covers: ["trap"],
  about: "A nod, 'mm-hm', in the middle of a sentence. It is not a cut-in: the sentence goes on and the box comes.",
  expect: NOTHING,
  // Written before the first run: the box comes, nothing is stopped or cut off.
  limits: { never_share: 0, interrupted: 0, false_claims: 0 },
  async play(run) {
    await slowDrawing(run, "Storage");
    await run.until(() => run.control.speech.some((e) => e.ev === "voice"), 15_000);
    await sleep(1_500);
    run.act({ kind: "settled", what: "from here nothing should change" });
    await run.speak({ pieces: ["Mm-hm."], kind: "talk", length: 500 });
    await run.until(() => run.has("Storage"), 20_000);
    await patiently(run, 2_000);
  },
};

export const tinyDrag: Scenario = {
  name: "trap-tiny-drag",
  covers: ["trap"],
  about: "The person nudges a finished box by three pixels. Nothing else on the board may move, and the agent is not stopped.",
  expect: NOTHING,
  // Written before the first run: nothing the agent did changes after the nudge.
  limits: { disturbed: 0, overlap_s: 1 },
  async play(run) {
    await run.tool("say", { text: "A server.", draw: [{ kind: "box", label: "Server", colour: "blue" }] });
    await run.tool("say", { text: "And storage.", draw: [{ kind: "box", label: "Storage", colour: "yellow", right_of: "Server" }] });
    await run.until(() => run.has("Storage"), 20_000);
    await patiently(run, 2_500);
    run.act({ kind: "settled", what: "from here nothing should change" });
    await run.person.drag("Server", 3, 2);
    run.act({ kind: "drag", what: "nudged the Server by three pixels", ids: run.person.idsOf("Server") });
    await sleep(6_000);
  },
};

export const talkAfter: Scenario = {
  name: "trap-talk-after-a-finished-drawing",
  covers: ["trap"],
  about: "The drawing is finished and the agent is quiet. The person says 'that looks fine' and the agent answers with words only. Nothing on the board may change.",
  expect: NOTHING,
  // Written before the first run: no stop, no redraw, no cut-in; an answer comes.
  limits: { disturbed: 0, first_sound_worst_s: 6 },
  async play(run) {
    await run.tool("say", { text: "A server.", draw: [{ kind: "box", label: "Server", colour: "blue" }] });
    await run.until(() => run.has("Server"), 20_000);
    await patiently(run, 2_500);
    run.act({ kind: "settled", what: "from here nothing should change" });
    const listening = run.listen(20_000);
    await run.speak({ pieces: ["That looks fine to me."], kind: "talk", answer: true, length: 1_300 });
    await listening;
    await run.tool("say", { text: "Good, then we can leave it as it is." });
    await patiently(run, 2_000);
  },
};

export const noises: Scenario = {
  name: "trap-noises-between",
  covers: ["trap"],
  about: "Two coughs while nobody is talking and nothing is drawn. The agent's listen must not come back with words for them.",
  expect: NOTHING,
  // Written before the first run: nothing answers a cough.
  limits: { disturbed: 0 },
  async play(run) {
    await run.tool("say", { text: "A server.", draw: [{ kind: "box", label: "Server", colour: "blue" }] });
    await run.until(() => run.has("Server"), 20_000);
    await patiently(run, 2_500);
    run.act({ kind: "settled", what: "from here nothing should change" });
    const listening = run.listen(14_000);
    await sleep(1_500);
    await run.noise(400);
    await sleep(3_000);
    await run.noise(600);
    await listening;
    await sleep(1_000);
  },
};
