// Faults that the live calls of beta 11 showed, one scenario each (`live-N` is the item's number).

import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { sleep } from "../run.ts";
import { patiently, UPLOAD } from "./common.ts";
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
