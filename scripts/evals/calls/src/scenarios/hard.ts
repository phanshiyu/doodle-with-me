// The rule that faults in the agent's own drawing are errors: one where a written reason is the
// only way through, one where there is no reason and the plan must not be taken, and a trap where
// legal drawings must never be refused. The names and words are made up for this eval.

import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { patiently } from "./common.ts";

/** Two parts told to stand in the same cell: that cannot be had without saying why. */
const SAME_CELL = [
  "flowchart LR",
  '  A@{ shape: service, label: "Cache", at: "B2" }',
  '  B@{ shape: service, label: "Cache copy", at: "B2" }',
  "  A --> B",
].join("\n");

export const reasonNeeded: Scenario = {
  name: "reason-is-needed",
  covers: ["hard"],
  about:
    "A plan puts two parts in one cell. It is refused once, the agent writes why, and the plan is taken and shown. One refusal, one reason, nothing more.",
  expect: { ...NOTHING, refusals: 1, reasons: 1 },
  // Written before the first run: refused once and only once, a reason written, both parts shown.
  limits: { refusals: 1, refused_in_a_row: 1, reasons_given: 1, reasons_missing: 0, refusals_missing: 0, never_share: 0, loose_arrows: 0 },
  async play(run) {
    await run.tool("say", { text: "A cache, and a copy of it.", draw: [{ kind: "box", label: "Start", at: "A1" }] });
    await run.tool("plan", { name: "Copies", text: SAME_CELL });
    await run.tool("plan", {
      name: "Copies",
      text: SAME_CELL,
      on_purpose: [{ things: ["Cache", "Cache copy"], why: "the copy is drawn on the cache to show it is the same data" }],
    });
    await run.tool("say", {
      text: "Here is the cache, and the copy on top of it.",
      draw: [
        { kind: "show", target: "Cache" },
        { kind: "show", target: "Cache copy" },
      ],
    });
    await run.until(() => run.has("Cache copy"), 30_000);
    await patiently(run, 2_000);
  },
};

export const reasonMissing: Scenario = {
  name: "reason-is-missing",
  covers: ["hard"],
  about:
    "The same plan, and the agent has no reason to give. It is refused, nothing of it is drawn or kept, and the agent draws something else instead.",
  expect: { ...NOTHING, refusals: 1, never: ["Cache copy"] },
  // Written before the first run: one refusal, none repeated, and nothing the plan held is on the board.
  limits: { refusals: 1, refused_in_a_row: 1, reasons_given: 0, refusals_missing: 0, left_after_refusal: 0 },
  async play(run) {
    await run.tool("say", { text: "A cache.", draw: [{ kind: "box", label: "Start", at: "A1" }] });
    await run.tool("plan", { name: "Copies", text: SAME_CELL });
    // No reason, so the agent changes its mind and draws one part.
    await run.tool("say", { text: "Just the cache, then.", draw: [{ kind: "box", label: "Cache", right_of: "Start" }] });
    await run.until(() => run.has("Cache"), 30_000);
    await run.tool("look", {});
    await patiently(run, 2_000);
  },
};

const GROUPED = ["flowchart LR", "  subgraph G [Group]", "    A[Web] -->|calls| B[API]", "  end"].join("\n");

export const legalTrap: Scenario = {
  name: "trap-legal-drawings-are-never-refused",
  covers: ["trap"],
  about:
    "Parts in an area, a ring round two things, a label on its own arrow, an arrow between neighbours and a box beside them. All legal, so none may be refused.",
  expect: NOTHING,
  // Written before the first run: no call refused, everything asked for is drawn.
  limits: { refusals: 0, refused_in_a_row: 0, never_share: 0, loose_arrows: 0, arrow_through: 0, arrow_words_on: 0 },
  async play(run) {
    await run.tool("plan", { name: "Group", text: GROUPED });
    await run.tool("say", {
      text: "The web calls the API, both in a group.",
      draw: [
        { kind: "show", target: "Web" },
        { kind: "show", target: "API" },
        { kind: "show", target: "Web -> API" },
      ],
    });
    await run.until(() => run.has("API"), 30_000);
    await run.tool("say", { text: "These two are the hot path.", draw: [{ kind: "ring", around: ["Web", "API"] }] });
    await run.tool("say", { text: "A cache sits beside the API.", draw: [{ kind: "box", label: "Cache", right_of: "API" }] });
    await run.tool("say", { text: "The API reads from it.", draw: [{ kind: "arrow", from: "API", to: "Cache", label: "reads" }] });
    await run.until(() => run.has("API>Cache"), 30_000);
    await patiently(run, 2_000);
    await run.tool("look", {});
  },
};
