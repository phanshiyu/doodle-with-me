// E: the person drags the agent's boxes into a heap, on purpose. Each becomes theirs. Does the
// agent hear about it, can it still edit a list, and does the map still show the list's lines?

import { listenFor } from "../agent.ts";
import { list } from "../json.ts";
import { sleep } from "../run.ts";
import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";

const PARTS = ["Client", "Gateway", "Auth", "Feed", "Posts", "Cache", "Queue", "Worker"];
const FLOW = ["flowchart LR", ...PARTS.slice(1).map((p, i) => `  ${(PARTS[i] ?? "").slice(0, 1)}${String(i)}[${PARTS[i] ?? ""}] -->|calls| ${p.slice(0, 1)}${String(i + 1)}[${p}]`)].join("\n");

/** Four boxes on one spot, then quiet, while the agent's `listen` waits. */
export const heapListened: Scenario = {
  name: "heap-ends-a-waiting-listen",
  covers: ["E"],
  about: "The person drags four boxes onto one spot and is quiet. The agent's waiting listen ends with they_rearranged within 8 s, naming at least three of them, and the app does not say it again.",
  expect: NOTHING,
  // Written before the first run: told within 8 s of the last drag, once.
  limits: { heap_told_s: 8, heap_told_again: 0, lost: 0 },
  async play(run) {
    await run.tool("plan", { name: "Feed", text: FLOW });
    for (const part of PARTS.slice(0, 5)) await run.tool("say", { text: `The ${part} comes next.`, draw: [{ kind: "show", target: part }] });
    await run.until(() => run.has("Posts"), 45_000);
    await sleep(3_000);
    const listening = listenFor(run, 12_000);
    await run.person.fit();
    const spot = await run.person.corner();
    for (const [i, label] of PARTS.slice(0, 4).entries()) {
      const at = run.person.where(label);
      if (at === undefined) continue;
      await run.person.drag(label, spot.x + i * 12 - at.x, spot.y + i * 9 - at.y);
      run.act({ kind: "drag", what: `dragged ${label} into the heap`, ids: run.person.idsOf(label) });
      await sleep(350);
    }
    const heard = await listening;
    // As the tool says: mention it at once and offer to tidy, before drawing anything new. A second
    // listen does not hear of it again.
    if (heard !== undefined) await run.tool("say", { text: "I see you piled those boxes up. Want me to tidy them?" });
    await run.listen(6_000);
  },
};

export const heap: Scenario = {
  name: "boxes-dragged-into-a-heap",
  covers: ["E"],
  about: "Eight boxes and a list are dragged onto one spot. The agent is listening. It should be told, and still be able to edit the list.",
  expect: NOTHING,
  // Written before the first run: told within 20 s of the last drag; no edit refused; every line of
  // the list still named in the map; no line lost.
  limits: { notice_s: 20, edit_refused: 0, look_missing_lines: 0, lost: 0, never_share: 0 },
  async play(run) {
    await run.tool("plan", { name: "Feed", text: FLOW });
    for (const part of PARTS) await run.tool("say", { text: `The ${part} comes next.`, draw: [{ kind: "show", target: part }] });
    await run.tool("say", {
      text: "Here is what we need from it.",
      draw: [{ kind: "list", label: "Needs", lines: ["fast", "cheap", "safe", "small"], below: "Client" }],
    });
    await run.until(() => run.has("small") && run.has("Worker"), 45_000);
    await sleep(3_000);
    const listening = listenFor(run, 8_000);
    await run.person.fit();
    // Nine things onto one empty spot, a few pixels apart, as somebody does who is testing it.
    const spot = await run.person.corner();
    for (const [i, label] of ["Needs", ...PARTS].entries()) {
      const at = run.person.where(label);
      if (at === undefined) continue;
      await run.person.drag(label, spot.x + i * 12 - at.x, spot.y + i * 9 - at.y);
      run.act({ kind: "drag", what: `dragged ${label} into the heap`, ids: run.person.idsOf(label) });
      await sleep(350);
    }
    // An agent that hears nothing for a while looks, as the tools tell it to, and says so when the
    // person has changed the board.
    let told = (await listening) !== undefined;
    if (!told) {
      const looked = await run.tool("look", { since: "last" });
      told = list(looked["changed"]).length > 0 || /your|their|moved|theirs/iu.test(JSON.stringify(looked["note"] ?? ""));
    }
    // What a good agent says once it knows.
    if (told) await run.tool("say", { text: "I see you piled those boxes up. Want me to tidy them?" });
    await run.tool("say", { text: "Let me cross one off.", draw: [{ kind: "strike", target: "Needs", text: "cheap" }] });
    await run.tool("say", { text: "And add one.", draw: [{ kind: "add", target: "Needs", text: "scalable" }] });
    await sleep(5_000);
    await run.tool("look", {});
  },
};
