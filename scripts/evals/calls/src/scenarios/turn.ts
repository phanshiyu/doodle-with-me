// Beta 14: the call bar always says whose turn it is. Speech takes its time to load, as a real one
// does; the person joins at once, and must not be told to go ahead until the agent can hear them.
// The words and the names are made up for this eval.

import { field, text } from "../json.ts";
import { sleep } from "../run.ts";
import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { opening, patiently } from "./common.ts";

export const speechLoadsSlowly: Scenario = {
  name: "speech-loads-slowly",
  covers: ["turn"],
  about: "Speech takes 6 s to load. The person is on the line from the start and is told that it is getting ready, and what for. 'Go ahead' comes only after speech is ready and the agent listens. Then the agent thinks for 7 s before it answers: the bar says so the whole time.",
  expect: NOTHING,
  // Written before the first run: the default limits of every replay (go ahead never early, no
  // stretch without a status, no flicker) and nothing else.
  limits: {},
  loadingMs: 6_000,
  async play(run) {
    const says = (state: string, detail = ""): boolean =>
      run.person.seen.some((s) => {
        const status = field(s.message, "status");
        return s.kind === "received" && field(s.message, "type") === "status" && field(status, "state") === state && (detail === "" || text(field(status, "waiting_for")) === detail);
      });
    // The call only began when speech was ready, so what came before is in the record already.
    if (!says("getting_ready", "speech")) throw new Error("the bar never said that it waits for speech");
    await opening(run, "Let's sketch an upload flow.", "Server");
    // The agent thinks, without a tool, for longer than 5 s.
    await sleep(7_000);
    await run.tool("say", { text: "A server takes the uploads.", draw: [{ kind: "box", label: "Server", colour: "blue" }] });
    await run.until(() => run.has("Server"), 20_000);
    await patiently(run);
    const listening = run.listen(8_000);
    await sleep(3_000);
    if (!says("go_ahead")) throw new Error("the bar never said to go ahead");
    await listening;
  },
};
