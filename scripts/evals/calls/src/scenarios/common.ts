// Parts the scenarios share. The names and the wording are made up for this eval.

import type { Run } from "../run.ts";
import { sleep } from "../run.ts";

/** A small upload flow, as a plan. */
export const UPLOAD = [
  "flowchart LR",
  '  U@{ shape: person, label: "User" } -->|uploads| S[Server]',
  '  S -->|stores| B@{ shape: storage, label: "Blob storage" }',
  "  S --> D[(Database)]",
  "  U -.->|direct| B",
].join("\n");

/** Joins the call: the agent's first listen, answered by the person's first words. */
export const opening = async (run: Run, first: string, wants?: string): Promise<void> => {
  const listening = run.tool("listen", {});
  await sleep(500);
  await run.speak({ pieces: [first], kind: "ask", answer: true, length: 1_400, ...(wants === undefined ? {} : { wants }) });
  await listening;
};

/** Waits for the agent's voice to be quiet, as a person does before they speak again. */
export const patiently = async (run: Run, ms = 1_200): Promise<void> => {
  await sleep(300);
  while (run.agentBusy(ms)) await sleep(200);
};
