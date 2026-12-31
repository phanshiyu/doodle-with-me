// B, D, F, G: what a plan, a re-plan and the looks that follow leave on the board.

import { persist } from "../agent.ts";
import { list, text, type Obj } from "../json.ts";
import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { opening, patiently, UPLOAD } from "./common.ts";
import { sleep } from "../run.ts";

const PARTS = ["User", "Server", "Blob storage", "Database"];
const ARROWS = ["User -> Server", "Server -> Blob storage", "Server -> Database", "User -> Blob storage"];

/** What the agent does with a plan's answer, as the tool says: erase what is gone, show what is new. */
const follow = async (run: Parameters<Scenario["play"]>[0], result: Obj): Promise<void> => {
  for (const gone of list(result["gone"])) {
    await run.tool("say", { draw: [{ kind: "erase", target: text(gone) }] });
  }
  const parts = list(result["new"]).map((n) => text(n));
  for (const part of parts) await run.tool("say", { text: `Here is ${part}.`, draw: [{ kind: "show", target: part }] });
};

export const showParts = async (run: Parameters<Scenario["play"]>[0], parts: readonly string[]): Promise<void> => {
  for (const part of parts) await run.tool("say", { text: `Here is ${part}.`, draw: [{ kind: "show", target: part }] });
};

/** A plan with the storage first, as a person changes their mind about the design. */
const STORAGE_FIRST = [
  "flowchart LR",
  '  U@{ shape: person, label: "User" } -->|uploads| B@{ shape: storage, label: "Blob storage" }',
  "  B -->|serves| S[Server]",
  "  S -->|rows| D[(Database)]",
].join("\n");

const DOWNWARDS = UPLOAD.replace("flowchart LR", "flowchart TB");

export const replan: Scenario = {
  name: "replan-changes-the-design",
  covers: ["B"],
  about: "A flowchart is planned and shown, then planned again with the storage first, then top to bottom. Nothing may land on anything.",
  expect: NOTHING,
  // Written before the first run: no thing of the agent's on another for more than a second.
  limits: { overlap_s: 1, words_on_things: 0, loose_arrows: 0, stacked_arrows: 0 },
  async play(run) {
    await run.tool("plan", { name: "Upload", text: UPLOAD });
    await showParts(run, [...PARTS, ...ARROWS]);
    await run.until(() => run.has("Database"), 30_000);
    await patiently(run, 3_000);
    await follow(run, await run.tool("plan", { name: "Upload", text: STORAGE_FIRST }));
    await patiently(run, 3_000);
    await follow(run, await run.tool("plan", { name: "Upload", text: DOWNWARDS }));
    await patiently(run, 3_000);
    await run.tool("look", {});
  },
};

export const arrows: Scenario = {
  name: "arrows-join-what-they-should",
  covers: ["D"],
  about: "Parts are shown, the plan changes under them, and the arrows are shown after. Each must run between the two things it names.",
  expect: NOTHING,
  // Written before the first run: every arrow asked for is on the board and joins its two things.
  limits: { wrong_ends: 0, loose_arrows: 0, stacked_arrows: 0, never_share: 0, overlap_s: 1 },
  async play(run) {
    await run.tool("plan", { name: "Upload", text: UPLOAD });
    await showParts(run, PARTS);
    await run.until(() => run.has("Database"), 30_000);
    await patiently(run, 2_000);
    await run.tool("plan", { name: "Upload", text: STORAGE_FIRST.replace("S -->|rows| D[(Database)]", "S -->|rows| D[(Database)]\n  U -.->|direct| B") });
    await showParts(run, ["User -> Blob storage", "Blob storage -> Server", "Server -> Database"]);
    await patiently(run, 3_000);
    await run.tool("look", {});
  },
};

export const stale: Scenario = {
  name: "dropped-things-stay-in-look",
  covers: ["F"],
  about: "Three drawings are planned and then dropped by a changed plan, and three more are cut off and never redrawn. A later look must not still list them.",
  expect: { ...NOTHING, gone: ["Cache", "Queue", "Worker", "Sketch", "Mock", "Spare"] },
  // Written before the first run: a later look lists none of the dropped things.
  limits: { stale_in_look: 0, look_chars: 700 },
  async play(run) {
    const wide = [UPLOAD, "  S --> C{{Cache}}", "  S --> Q[[Queue]]", "  Q --> W[Worker]"].join("\n");
    await run.tool("plan", { name: "Upload", text: wide });
    await showParts(run, ["User", "Server"]);
    await run.until(() => run.has("Server"), 30_000);
    await run.tool("plan", { name: "Upload", text: UPLOAD });
    // Things the agent asked for, which were cut off by the person and never asked for again.
    for (const label of ["Sketch", "Mock", "Spare"]) {
      await run.tool("say", { text: `And a ${label} to look at, which takes a little while to say out loud.`, draw: [{ kind: "box", label, below: "Server" }] });
      await sleep(2_600);
      await run.speak({ pieces: ["no wait"], length: 500 });
      await run.tool("listen", {});
    }
    await patiently(run, 2_000);
    await run.tool("look", {});
    await run.tool("look", { since: "last" });
    await sleep(500);
    await run.tool("look", {});
  },
};

const SMALL = ["flowchart LR", "  S[Server] -->|stores| B@{ shape: storage, label: \"Blob storage\" }", "  S -->|rows| D[(Database)]"].join("\n");

export const reuse: Scenario = {
  name: "draw-on-the-existing-diagram",
  covers: ["G"],
  about: "The person asks for a cache on the diagram that is there, and for one user. The agent draws two users and a cache with no place, as a careless agent does; the app must keep them together.",
  expect: { ...NOTHING, reuse: true, plans: ["Upload"], once: [/^(user|viewer)$/iu] },
  // Written before the first run: one diagram, one user, nothing cut off from the rest.
  limits: { extra_plans: 0, twice: 0, islands: 0, never_share: 0 },
  async play(run) {
    await run.tool("plan", { name: "Upload", text: SMALL });
    await showParts(run, ["Server", "Blob storage", "Database"]);
    await run.until(() => run.has("Database"), 30_000);
    await patiently(run, 2_000);
    await opening(run, "Please add a cache to this diagram, and a user.", "Cache");
    await persist(run, "A cache for the server.", [{ kind: "box", label: "Cache", colour: "green" }], { until: "Cache" });
    await persist(run, "And the user.", [{ kind: "circle", label: "User", colour: "blue" }], { until: "User" });
    // A second person is refused. The refusal says what to do instead, and the agent does it: an
    // arrow from the person who is there, with what the viewer does written on it.
    const viewer = await run.tool("say", { text: "And a viewer who only reads.", draw: [{ kind: "circle", label: "Viewer", colour: "blue" }] });
    if (text(viewer["error"]).startsWith("refused:")) {
      await run.tool("say", { text: "The viewer is the same person, who only reads.", draw: [{ kind: "arrow", from: "User", to: "Cache", label: "Viewer reads" }] });
    }
    await run.until(() => run.has("Viewer"), 20_000);
    await patiently(run, 2_000);
  },
};

export const second: Scenario = {
  name: "second-diagram-needs-a-reason",
  covers: ["G"],
  about: "A diagram is on the board and the agent plans another under a new name, as a careless agent does for an example. It is refused, and the agent changes the diagram that is there instead.",
  expect: { ...NOTHING, reuse: true, plans: ["Upload"], refusals: 1 },
  // Written before the first run: one diagram in the end, the refusal came, and what was asked for is on the board.
  limits: { extra_plans: 0, refusals_missing: 0, never_share: 0, islands: 0 },
  async play(run) {
    await run.tool("plan", { name: "Upload", text: SMALL });
    await showParts(run, ["Server", "Blob storage", "Database"]);
    await run.until(() => run.has("Database"), 30_000);
    await patiently(run, 2_000);
    const other = await run.tool("plan", { name: "Cache example", text: ["flowchart LR", "  S[Server] --> C{{Cache}}"].join("\n") });
    if (text(other["error"]).startsWith("refused:")) {
      const changed = await run.tool("plan", { name: "Upload", text: [SMALL, "  S --> C{{Cache}}"].join("\n") });
      await showParts(run, list(changed["new"]).map((n) => text(n)));
    }
    await run.until(() => run.has("Cache"), 30_000);
    await patiently(run, 2_000);
  },
};
