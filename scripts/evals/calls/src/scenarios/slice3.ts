// Faults that the live calls of beta 11 showed, one scenario each (`live-N` is the item's number).

import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { sleep } from "../run.ts";
import { persist } from "../agent.ts";
import { opening, patiently, UPLOAD } from "./common.ts";
import { isArrow } from "../geometry.ts";
import { showParts } from "./plans.ts";

const DOWN = UPLOAD.replace("flowchart LR", "flowchart TB");

export const flipped: Scenario = {
  name: "direction-change-lays-out-afresh",
  covers: ["live-1"],
  about:
    "A flowchart left to right is planned and shown, the person drags the database, and the same flowchart is planned top to bottom. The agent's parts must end up from top to bottom and say they were laid out afresh; what the person moved stays where they put it.",
  expect: NOTHING,
  // Written before the first run: nothing lies on anything, and the arrows are clean.
  limits: { overlap_s: 1, words_on_things: 0, loose_arrows: 0, stacked_arrows: 0, arrow_through: 0 },
  async play(run) {
    await run.tool("plan", { name: "Upload", text: UPLOAD });
    await showParts(run, ["User", "Server", "Database"]);
    await run.until(() => run.has("Database"), 30_000);
    await patiently(run, 2_000);
    const user = run.person.where("User");
    const server = run.person.where("Server");
    if (user === undefined || server === undefined || !(user.x < server.x)) throw new Error("the plan did not run from left to right");
    await run.person.fit();
    await run.person.drag("Database", 0, 220);
    run.act({ kind: "drag", what: "dragged the Database down", ids: run.person.idsOf("Database") });
    await sleep(1_000);
    const theirs = run.person.where("Database");
    const answer = await run.tool("plan", { name: "Upload", text: DOWN });
    if (typeof answer["laid_out_afresh"] !== "string") throw new Error("the answer did not say the diagram was laid out afresh");
    const down = (): boolean => {
      const a = run.person.where("User");
      const b = run.person.where("Server");
      return a !== undefined && b !== undefined && a.y + a.height < b.y;
    };
    let done = false;
    for (let i = 0; i < 60 && !done; i += 1) {
      await sleep(250);
      done = down();
    }
    if (!done) throw new Error(`the parts did not move to run top to bottom: ${JSON.stringify([run.person.where("User"), run.person.where("Server"), run.person.where("Database")])}`);
    const now = run.person.where("Database");
    if (theirs === undefined || now === undefined || Math.abs(theirs.x - now.x) > 3 || Math.abs(theirs.y - now.y) > 3) {
      throw new Error("the Database the person moved did not stay where they put it");
    }
    await patiently(run, 2_000);
  },
};

export const growing: Scenario = {
  name: "list-dragged-by-an-arrow-grows",
  covers: ["live-2"],
  about:
    "A list is drawn, and the person drags it so that its foot lies just above an arrow of the agent's. The agent adds four lines to it: each goes through, though the longer list would touch the arrow, because where the list lies is the person's.",
  expect: NOTHING,
  // Written before the first run: no call refused, and every line on the list.
  limits: { refusals: 0, lost: 0, never_share: 0 },
  async play(run) {
    await run.tool("plan", { name: "Upload", text: UPLOAD });
    await showParts(run, ["User", "Server", "Database", "Server -> Database"]);
    await run.tool("say", { text: "What we need from it.", draw: [{ kind: "list", label: "Needs", lines: ["fast", "cheap"], below: "User" }] });
    await run.until(() => run.has("cheap") && run.has("Server > Database"), 45_000);
    await patiently(run, 2_000);
    await run.person.fit();
    const line = run.person.board().filter(isArrow).find((a) => a.endId !== undefined && a.startId !== undefined && Math.abs((a.from?.[0] ?? 0) - (a.to?.[0] ?? 0)) > 80);
    const list = run.person.where("Needs");
    if (line === undefined || list === undefined) throw new Error("no arrow or no list to put it by");
    const middle = ((line.from?.[0] ?? 0) + (line.to?.[0] ?? 0)) / 2;
    const top = Math.min(line.from?.[1] ?? 0, line.to?.[1] ?? 0);
    await run.person.drag("Needs", middle - (list.x + list.width / 2), top - 10 - (list.y + list.height));
    run.act({ kind: "drag", what: "dragged the list by the arrow", ids: run.person.idsOf("Needs") });
    await sleep(1_000);
    for (const text of ["scalable", "private", "simple", "small"]) {
      await run.tool("say", { text: `And ${text}.`, draw: [{ kind: "add", target: "Needs", text }] });
      await sleep(400);
    }
    await run.until(() => run.has("small"), 15_000);
    await patiently(run, 2_000);
  },
};

const CROSSING = [
  "flowchart LR",
  '  a@{ label: "Alpha", at: "A1" } -->|one| d@{ label: "Delta", at: "C3" }',
  '  b@{ label: "Bravo", at: "A3" } -->|two| c@{ label: "Charlie", at: "C1" }',
].join("\n");

export const crossing: Scenario = {
  name: "plan-crossing-is-shown-not-refused",
  covers: ["live-9"],
  about: "A plan whose two arrows have to cross is taken with a note. Showing its parts and its arrows must not be refused for that crossing.",
  expect: NOTHING,
  // Written before the first run: no call refused, and everything the agent showed is on the board.
  limits: { refusals: 0, never_share: 0, loose_arrows: 0 },
  async play(run) {
    const answer = await run.tool("plan", { name: "Cross", text: CROSSING });
    if (!JSON.stringify(answer["problems"] ?? []).includes("cross")) throw new Error("the plan did not say that its arrows cross");
    await showParts(run, ["Alpha", "Delta", "Bravo", "Charlie", "Alpha -> Delta", "Bravo -> Charlie"]);
    await run.until(() => run.has("Alpha > Delta") && run.has("Bravo > Charlie"), 45_000);
    await patiently(run, 2_000);
  },
};

const SCRAPS = ["Him", "Hem", "Ham", "Hmm", "Hum", "Hem"];

export const scraps: Scenario = {
  name: "unsure-scraps-do-not-refuse-the-sentence",
  covers: ["live-3"],
  about:
    "The person says \"Yes, do that.\" and then mumbles six short words speech is not sure of, a second apart. The agent's sentence must go out at the first try, not come back as a cut-in each time.",
  expect: NOTHING,
  // Written before the first run: no sentence is refused for the scraps, the drawing comes within 9 s of the yes, and the agent
  // never has to say it again. (Later mumbles may still stop its voice: two readings that agree earn a stop.)
  limits: { refused_for_scraps: 0, latency_worst_s: 9, asked_again: 0, never_share: 0 },
  async play(run) {
    await opening(run, "Let's sketch an upload flow.");
    await run.tool("say", { text: "Shall I add storage for the photos?" });
    await patiently(run);
    const person = (async () => {
      await run.speak({ pieces: ["Yes, do that."], kind: "agree", wants: "Blob storage", answer: true, length: 1_400 });
      for (const word of SCRAPS) {
        await sleep(1_100);
        await run.speak({ pieces: [word], sure: false, length: 500 });
      }
    })();
    const agent = (async () => {
      await run.listen(15_000);
      // The agent takes a while over its sentence, as a model does, and the first mumble is in by then.
      await sleep(2_200);
      await persist(run, "Here is the blob storage for the photos.", [{ kind: "box", label: "Blob storage", colour: "yellow" }], {
        until: "Blob storage",
        tries: 6,
      });
    })();
    await Promise.all([person, agent]);
    await run.until(() => run.has("Blob storage"), 30_000);
    await sleep(1_000);
  },
};

const REMARKS = ["Add a database.", "Add a cache.", "Add a queue.", "And a worker too."];

export const several: Scenario = {
  name: "several-remarks-come-one-by-one",
  covers: ["live-4"],
  about:
    "While the agent is busy the person makes four remarks, a second or two apart. The agent's listen brings them joined in said and one by one in each, and the agent draws what each asks for. None may be forgotten.",
  expect: NOTHING,
  // Written before the first run: everything asked for is on the board, and nobody asks again.
  limits: { never_share: 0, asked_again: 0, repeats: 0 },
  async play(run) {
    await opening(run, "Let's sketch an upload flow.");
    await run.tool("say", { text: "Sure, I'll start with the server.", draw: [{ kind: "box", label: "Server", colour: "blue" }] });
    await patiently(run);
    // The agent is working, not listening, while they talk.
    await run.speak({ pieces: REMARKS, gap: 1_500, kind: "ask", length: 700 });
    await sleep(1_500);
    const heard = await run.tool("listen", {});
    const each = Array.isArray(heard["each"]) ? heard["each"] : [];
    if (each.length < 2) throw new Error(`the remarks did not come one by one: ${JSON.stringify(heard)}`);
    await sleep(1_300);
    for (const label of ["Database", "Cache", "Queue", "Worker"]) {
      await run.tool("say", { text: `Here is the ${label}.`, draw: [{ kind: "box", label, colour: "yellow" }] });
    }
    await run.until(() => run.has("Worker"), 30_000);
    await patiently(run, 2_000);
  },
};

const SMALL = ["flowchart LR", '  S[Server] -->|stores| D[(Database)]'].join("\n");
const GROWN = ["flowchart LR", "  U@{ shape: person, label: \"User\" } --> S[Server]", "  S -->|stores| D[(Database)]", "  S --> C{{Cache}}"].join("\n");

export const copy: Scenario = {
  name: "same-diagram-under-a-new-name-is-refused",
  covers: ["live-10"],
  about:
    "A small diagram is planned and shown. The agent plans the grown diagram under a new name with a long reason, as if it replaced the old one: refused whatever the reason says, and told to plan the old name again. Then it does.",
  expect: { once: [], reuse: true, plans: ["Upload"], gone: [] },
  // Written before the first run: only one diagram, a refusal for the copy, nothing twice.
  limits: { extra_plans: 0, refusals_missing: 0, twice: 0, islands: 0, never_share: 0 },
  async play(run) {
    await run.tool("plan", { name: "Upload", text: SMALL });
    await showParts(run, ["Server", "Database", "Server -> Database"]);
    await run.until(() => run.has("Database"), 30_000);
    await patiently(run, 2_000);
    const reason = "It replaces the two-part sketch, keeping its server and database in the full video site, so it is the same diagram grown.";
    const copied = await run.tool("plan", { name: "Video site", text: GROWN, new_diagram_because: reason });
    const error = typeof copied["error"] === "string" ? copied["error"] : "";
    if (!error.includes("plan that name again")) throw new Error(`the copy was not refused as a copy: ${JSON.stringify(copied)}`);
    const grown = await run.tool("plan", { name: "Upload", text: GROWN });
    for (const part of Array.isArray(grown["new"]) ? grown["new"] : []) {
      if (typeof part === "string") await run.tool("say", { text: `And ${part}.`, draw: [{ kind: "show", target: part }] });
    }
    await run.until(() => run.has("Cache"), 30_000);
    await patiently(run, 2_000);
  },
};
