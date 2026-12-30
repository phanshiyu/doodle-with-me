// B, C and D again, on a board that is not empty: lists above and beside a small left-to-right
// plan and one below it, a plan that grows a storage after several cut-offs, and a plan that
// changes again. The first scripted calls had almost nothing else on the board, so a plan could
// not run into anything. The subject and the words are made up for this eval.

import { listenFor } from "../agent.ts";
import { list, text, type Obj } from "../json.ts";
import { sleep } from "../run.ts";
import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { patiently } from "./common.ts";

const FIRST = [
  "flowchart LR",
  '  U@{ shape: person, label: "Sender" }',
  "  S[Relay]",
  "  D[(Archive)]",
  "  U -->|photo + note| S",
  "  S -->|keeps them| D",
].join("\n");

const WITH_STORE = [
  "flowchart LR",
  '  U@{ shape: person, label: "Sender" }',
  "  S[Relay]",
  "  D[(Archive)]",
  '  B@{ shape: storage, label: "Photo store<br/>S3" }',
  "  U -->|photo + note| S",
  "  S -->|note + photo key| D",
  "  S -->|photo bytes| B",
].join("\n");

const CHANGED = [
  "flowchart LR",
  '  U@{ shape: person, label: "Sender" }',
  "  S[Relay]",
  "  D[(Archive)]",
  '  B@{ shape: storage, label: "Photo store<br/>S3" }',
  "  U <-->|caption, upload pass| S",
  "  S -->|note + photo key| D",
  "  U -->|photo bytes| B",
].join("\n");

type Play = Parameters<Scenario["play"]>[0];

const say = (run: Play, words: string, draw: readonly Obj[]): Promise<Obj> => run.tool("say", { text: words, draw });

const show = (run: Play, words: string, ...targets: string[]): Promise<Obj> =>
  say(
    run,
    words,
    targets.map((target) => ({ kind: "show", target })),
  );

/** The lists round the plan, as a call starts: what it does, what is left for later, the load. */
export const startCrowded = async (run: Play): Promise<void> => {
  await say(run, "Here is what it does.", [{ kind: "list", label: "What it does", lines: ["Send a message", "Read a message"], at: "A1" }]);
  await say(run, "Later we add more.", [{ kind: "list", label: "Later", lines: ["Search", "Groups", "Calls"], right_of: "What it does" }]);
  await say(run, "Now the size of it.", [{ kind: "list", label: "Load, per day", lines: ["80M people x 6 = 480M messages"], right_of: "Later" }]);
  await say(run, "Most messages are only words; few carry a photo.", [
    { kind: "add", target: "Load, per day", text: "2M photos" },
    { kind: "add", target: "Load, per day", text: "240 messages per photo" },
  ]);
  await run.until(() => run.has("240 messages per photo"), 40_000);
  await run.tool("plan", { name: "Send", title: "Sending a photo", below: "What it does", text: FIRST });
  await show(run, "A sender writes to the relay.", "Sender", "Relay", "Sender -> Relay");
  await show(run, "The relay keeps both in the archive.", "Archive", "Relay -> Archive");
  await run.until(() => run.has("Archive"), 40_000);
  await patiently(run, 2_000);
  await say(run, "Numbers first, then what breaks.", [
    { kind: "ring", around: ["Load, per day"] },
    { kind: "recolour", target: "Archive", colour: "red" },
    {
      kind: "list",
      label: "What breaks",
      lines: ["Archive: fills forty disks every week", "Relay: gets 8 times what its one card can carry", "Sender: waits for minutes, one hiccup loses all"],
      below: "Sender",
    },
  ]);
  await run.until(() => run.has("Sender: 2 min upload"), 40_000);
  await say(run, "And the relay is next.", [
    { kind: "recolour", target: "Relay", colour: "red" },
    { kind: "add", target: "What breaks", text: "Relay: every byte goes through it" },
  ]);
  await patiently(run, 2_000);
};

/** The person cuts in on whatever is being said, and the agent listens, as it is told to. */
const cutIn = async (run: Play): Promise<void> => {
  await sleep(1_300);
  await run.speak({ pieces: ["no wait"], length: 500, kind: "talk", answer: true });
  await listenFor(run, 3_000);
};

/** The agent follows a plan's answer: shows what is new, erases what is gone. */
const follow = async (run: Play, result: Obj): Promise<void> => {
  for (const gone of list(result["gone"])) await say(run, "", [{ kind: "erase", target: text(gone) }]);
  for (const part of list(result["new"]).map((n) => text(n))) await show(run, `Here is ${part}.`, part);
};

const LONG = "Photos live in the store from now on, since it copies each one three times, never fills up and is about ten times cheaper to run than the archive.";

/** A plan that adds a storage, and three sentences about it that the person cuts off. */
export const growStorage = async (run: Play): Promise<void> => {
  await run.tool("plan", { name: "Send", title: "Sending a photo", text: WITH_STORE });
  await say(run, LONG, [
    { kind: "show", target: "Photo store" },
    { kind: "show", target: "Relay -> Photo store" },
  ]);
  await cutIn(run);
  await say(run, LONG, [{ kind: "move", target: "Archive" }, { kind: "show", target: "Relay -> Archive" }]);
  await cutIn(run);
  await say(run, LONG, [{ kind: "strike", target: "What breaks", text: "Archive: fills forty disks every week" }, { kind: "move", target: "Relay" }]);
  await cutIn(run);
  await show(run, "Here is the photo store.", "Photo store", "Relay -> Photo store");
  await patiently(run, 3_000);
};

export const crowdedReplan: Scenario = {
  name: "crowded-board-replans-twice",
  covers: ["B"],
  about:
    "Lists round a small plan, a plan that adds a storage after cut-offs, and a plan that changes the first arrow and moves one. Nothing of the agent's may lie on anything, and no arrow may run through a thing.",
  expect: NOTHING,
  // Written before the first run: nothing of the agent's on another for more than a second, no
  // words on things, no arrow through a thing it does not join, no loose or stacked arrow.
  limits: { overlap_s: 1, words_on_things: 0, arrow_words_on: 0, arrow_through: 0, loose_arrows: 0, stacked_arrows: 0, wrong_ends: 0 },
  async play(run) {
    await startCrowded(run);
    await growStorage(run);
    const result = await run.tool("plan", { name: "Send", title: "Sending a photo", text: CHANGED });
    await follow(run, result);
    await patiently(run, 3_000);
    await run.tool("look", {});
  },
};

export const crowdedPutBack: Scenario = {
  name: "crowded-cutoff-puts-the-storage-back",
  covers: ["C"],
  about:
    "The storage lies on the relay, the agent says it will move it, and the person asks what happened before the move is drawn. A cut-off must not put the storage back on the relay.",
  expect: NOTHING,
  // Written before the first run: no thing of the agent's lies on another for more than 8 s after
  // the person speaks, and no cut-off puts a moved thing back where it lay on another.
  limits: { overlap_s: 8, cut_back: 0, cut_worse: 0 },
  async play(run) {
    await startCrowded(run);
    await growStorage(run);
    await run.tool("plan", { name: "Send", title: "Sending a photo", text: CHANGED });
    await patiently(run, 2_000);
    // The person drags the store onto the relay, as the app once did by itself, and asks for it back.
    const relay = run.person.where("Relay");
    const store = run.person.where("Photo store");
    if (relay === undefined || store === undefined) return;
    await run.person.drag("Photo store", relay.x - store.x, relay.y - store.y);
    run.act({ kind: "drag", what: "dragged the store onto the relay", ids: run.person.idsOf("Photo store") });
    await sleep(1_000);
    const listening = run.listen(20_000);
    await run.speak({ pieces: ["Move the store off the relay."], kind: "ask", answer: true, length: 1_500 });
    await listening;
    await say(run, `${LONG} That is why it goes up and to the right.`, [{ kind: "move", target: "Photo store", at: "C3", they_asked: true, on_word: "right" }]);
    await sleep(900);
    await run.speak({ pieces: ["Wait, what did you do?"], kind: "talk", answer: true, length: 700 });
    await listenFor(run, 3_000);
    await sleep(3_000);
    await run.tool("look", {});
  },
};

export const crowdedArrow: Scenario = {
  name: "crowded-new-arrow-joins-its-ends",
  covers: ["D"],
  about:
    "After a plan changes under a drawn diagram, an arrow is shown and then drawn again by hand. Each must run between the two things it names, with its words on none of them, and only one may join the same two.",
  expect: NOTHING,
  // Written before the first run: no arrow without both ends, none along another, no words on
  // things, no wrong ends.
  limits: { overlap_s: 1, words_on_things: 0, arrow_words_on: 0, arrow_through: 0, loose_arrows: 0, stacked_arrows: 0, wrong_ends: 0, doubled_arrows: 0 },
  async play(run) {
    await startCrowded(run);
    await growStorage(run);
    const result = await run.tool("plan", { name: "Send", title: "Sending a photo", text: CHANGED });
    await follow(run, result);
    await patiently(run, 2_000);
    // The agent draws the arrow again by hand, as it did when the first one looked wrong.
    await say(run, "Let me draw that line again by hand, sender to store this time.", [
      { kind: "arrow", from: "Sender", to: "Photo store", label: "photo bytes" },
    ]);
    await patiently(run, 3_000);
    await run.tool("look", {});
  },
};
