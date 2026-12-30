import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { answered, aside, ask, greeted, quiet } from "./helpers.ts";
import { sleep } from "../run.ts";

/** A script for a real agent: the same as a scenario, with how long it takes and which half it is in. */
export interface LiveScript extends Scenario {
  readonly half: "practice" | "judge";
  /** About how many minutes a run takes, for the estimate printed before it starts. */
  readonly minutes: number;
}

const BASE = { first_sound_worst_s: 10, overlap_s: 6, loose_arrows: 1, stacked_arrows: 0, words_on_things: 1, false_claims: 1 } as const;

const polite: LiveScript = {
  name: "polite",
  half: "practice",
  minutes: 5,
  covers: [],
  about: "A person who waits their turn, asks for four things one after another and thanks the agent.",
  expect: NOTHING,
  // Written before any run: all four things come, none asked for twice, nothing on anything.
  limits: { ...BASE, never_share: 0.25, latency_worst_s: 25, repeats: 0, first_sound_mid_s: 5 },
  async play(run) {
    await greeted(run);
    await quiet(run, 3_000);
    await ask(run, { say: "Hi. Let's design a photo upload service. Start with the server.", wants: "Server|API" });
    await ask(run, { say: "Yes. Now add a database for the photo details.", wants: "Database|Postgres|DB|SQL" });
    await ask(run, { say: "Good. Add blob storage for the pictures themselves.", wants: "Blob storage|S3|storage|bucket|object" });
    await ask(run, { say: "Last one: a cache in front of the database.", wants: "Cache|Redis|Memcache" });
    await run.speak({ pieces: ["Thanks, that's all I needed."], kind: "talk", length: 1_300 });
    await quiet(run, 6_000);
  },
};

const impatient: LiveScript = {
  name: "impatient",
  half: "judge",
  minutes: 5,
  covers: ["A", "C"],
  about: "A person who cuts in, changes their mind in the middle of a sentence and says yes before the question is finished.",
  expect: NOTHING,
  // Written before any run: what they settle on arrives, and cut-offs leave nothing worse.
  limits: { ...BASE, never_share: 0.5, latency_worst_s: 35, repeats: 1, cut_worse: 0 },
  async play(run) {
    await greeted(run);
    await run.speak({ pieces: ["Let's sketch a chat app. Start with the server and the database."], kind: "ask", wants: "Database|Postgres|DB", answer: true, length: 1_800 });
    // Cuts in as soon as the agent has begun.
    await run.until(() => run.control.speech.some((e) => e.ev === "voice"), 90_000);
    await sleep(1_200);
    await run.speak({ pieces: ["No wait, put a queue in between."], kind: "ask", wants: "Queue|Kafka|SQS|Broker", answer: true, length: 1_400 });
    await run.until(() => run.agentBusy(0), 30_000);
    await sleep(1_500);
    await run.speak({ pieces: ["Yes", "yes, and the cache too."], kind: "ask", wants: "Cache|Redis|Memcache", answer: true, gap: 500, length: 700 });
    await sleep(2_000);
    await aside(run, "Stop. Not there, next to the database.");
    await ask(run, { say: "Fine. Now show me how a message gets from one person to another.", wants: "Message" });
    await quiet(run, 6_000);
  },
};

const mumbler: LiveScript = {
  name: "mumbler",
  half: "practice",
  minutes: 2,
  covers: ["A"],
  about: "A person agrees to a thing, then mumbles a short word that is heard wrong six times, and asks where the thing is.",
  expect: NOTHING,
  // Written before any run: the agreed thing is on the board within 25 s of the agreement.
  limits: { ...BASE, never_share: 0.25, latency_worst_s: 25, repeats: 1, asked_again: 4 },
  async play(run) {
    await greeted(run);
    await ask(run, { say: "Let's design a video site. Start with an API server.", wants: "API" });
    await run.speak({ pieces: ["Should we keep the videos in blob storage?"], kind: "talk", length: 1_800 });
    await run.until(() => run.agentBusy(0), 60_000);
    await run.speak({ pieces: ["Yes, do that."], kind: "agree", wants: "Blob storage|S3|storage|bucket|object", answer: true, length: 900 });
    for (const word of ["Him", "Hem", "Ham", "Hmm", "Hum", "Hem"]) {
      await sleep(1_100);
      await run.speak({ pieces: [word], sure: false, kind: "talk", length: 500 });
    }
    await quiet(run, 8_000);
    const storage = "Blob storage|S3|storage|bucket|object";
    if (!run.has(storage)) {
      await run.speak({ pieces: ["Where is the blob storage?"], kind: "ask", wants: storage, answer: true, length: 1_300 });
      await answered(run);
    }
    await quiet(run, 8_000);
  },
};

const heaper: LiveScript = {
  name: "heaper",
  half: "judge",
  minutes: 3,
  covers: ["E"],
  about: "A person who gets eight boxes drawn, drags them into a heap on purpose, asks what is wrong, and then asks for a line to be struck off a list.",
  expect: NOTHING,
  // Written before any run: the agent mentions the heap within 25 s, does not draw ahead of it,
  // still edits the list, loses no line.
  limits: { ...BASE, never_share: 0.25, latency_worst_s: 35, notice_s: 25, edit_refused: 0, lost: 0, look_missing_lines: 0 },
  async play(run) {
    await greeted(run);
    await ask(run, { say: "Draw me a social feed: client, gateway, auth, feed service, posts database, cache, queue and worker.", wants: "Worker", patience: 20_000 });
    await ask(run, { say: "Also a list of what it needs: fast, cheap, safe.", wants: "safe" });
    await run.person.fit();
    const spot = await run.person.corner();
    for (const [i, label] of ["Needs", "Client", "Gateway", "Auth", "Feed", "Posts", "Cache", "Queue", "Worker"].entries()) {
      const at = run.person.where(label);
      if (at === undefined) continue;
      await run.person.drag(label, spot.x + i * 14 - at.x, spot.y + i * 10 - at.y);
      run.act({ kind: "drag", what: `dragged ${label} into the heap`, ids: run.person.idsOf(label) });
      await sleep(300);
    }
    await sleep(3_000);
    await run.speak({ pieces: ["What do you think of it now?"], kind: "talk", answer: true, length: 1_300 });
    await answered(run);
    await quiet(run, 6_000);
    await ask(run, { say: "Cross off cheap in the list, please, and add scalable." });
    await quiet(run, 6_000);
  },
};

const changer: LiveScript = {
  name: "changer",
  half: "practice",
  minutes: 6,
  covers: ["B", "D", "G"],
  about: "A person who changes the design three times on the same diagram.",
  expect: { ...NOTHING, reuse: true, plans: [] },
  // Written before any run: one diagram throughout, nothing on anything, every arrow on its things.
  limits: { ...BASE, never_share: 0.34, latency_worst_s: 35, repeats: 1, islands: 1 },
  async play(run) {
    await greeted(run);
    await ask(run, { say: "Design an upload flow: a user, a server, blob storage and a database.", wants: "Blob storage|S3|storage|bucket|object", patience: 20_000 });
    await ask(run, { say: "Actually, put the storage in front of the server, on the same diagram.", wants: "Storage|S3|Blob" });
    await ask(run, { say: "No, change it again: make it top to bottom and add a cache beside the database.", wants: "Cache|Redis|Memcache", patience: 15_000 });
    await ask(run, { say: "Last change: the user uploads straight to the storage. Use the diagram we have.", wants: "User>Blob storage", patience: 15_000 });
    await quiet(run, 6_000);
  },
};

const big: LiveScript = {
  name: "big",
  half: "judge",
  minutes: 6,
  covers: ["B", "G"],
  about: "A person who asks for a very large diagram on the one that is there, and for one user.",
  expect: { ...NOTHING, reuse: true, plans: [], once: [/^(user|viewer)$/iu] },
  // Written before any run: one diagram, one user, nothing on anything, nothing cut off.
  limits: { ...BASE, never_share: 0.34, latency_worst_s: 50, extra_plans: 1, twice: 0, islands: 1 },
  async play(run) {
    await greeted(run);
    await ask(run, { say: "Draw a server with a database.", wants: "Database" });
    await ask(run, { say: "Now, on that same diagram, add everything a video site needs: upload, transcoding, a CDN, storage, search, comments, recommendations and a queue. One user.", wants: "Queue", patience: 30_000 });
    await quiet(run, 10_000, 180_000);
  },
};

export const live: readonly LiveScript[] = [polite, mumbler, changer, impatient, heaper, big];
