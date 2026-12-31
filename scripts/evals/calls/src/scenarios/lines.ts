// The rule that a line running too close to another is an error like an overlap: refused with
// both named and one change that works, and let through only by a written reason. The names and
// the words are made up for this eval.

import { text } from "../json.ts";
import type { Run } from "../run.ts";
import type { Scenario } from "../scenario.ts";
import { NOTHING } from "../score.ts";
import { patiently } from "./common.ts";

/**
 * Two services in a row with an arrow between them, a layer above everything and one below so
 * that no arrow can be led round, and two more boxes in the row under. The person drags the first
 * arrow down until it lies about 20 px above the line the next one will take.
 */
const lay = async (run: Run): Promise<void> => {
  await run.tool("say", {
    text: "A search asks the fare service for a price.",
    draw: [
      { kind: "box", label: "Search service", at: "A1" },
      { kind: "box", label: "Fare service", at: "C1" },
    ],
  });
  await run.tool("say", {
    text: "It sends the trip and gets a price back.",
    draw: [{ kind: "arrow", from: "Search service", to: "Fare service", label: "asks price" }],
  });
  await run.tool("say", {
    text: "Prices are kept in a cache, and rules in a list.",
    draw: [
      { kind: "box", label: "Quote cache", at: "A2" },
      { kind: "box", label: "Price list", at: "C2" },
    ],
  });
  await run.tool("say", {
    text: "Above them is the edge, and below them the data.",
    draw: [
      { kind: "box", label: "Edge layer", at: "A0:D0" },
      { kind: "box", label: "Data layer", at: "A4:D4" },
    ],
  });
  await run.until(() => run.has("asks price") && run.has("Price list") && run.has("Data layer"), 30_000);
  await patiently(run, 2_000);
  const before = run.person.where("asks price");
  await run.person.drag("asks price", 0, 202);
  run.act({ kind: "drag", what: "pulled the first arrow down", ids: run.person.idsOf("asks price") });
  await run.until(() => {
    const now = run.person.where("asks price");
    return before !== undefined && now !== undefined && now.y > before.y + 150;
  }, 10_000);
  await patiently(run, 1_000);
};

const ARROW = { kind: "arrow", from: "Quote cache", to: "Price list", label: "reads" } as const;

/** What an agent does with a refusal: reads the change it names and makes it, before the arrow. */
const mended = (why: string): readonly Record<string, unknown>[] => {
  const moved = /move "([^"]+)" to ([-A-Z0-9:]+) with at/u.exec(why);
  if (moved?.[1] !== undefined && moved[2] !== undefined) return [{ kind: "move", target: moved[1], at: moved[2] }, ARROW];
  return [];
};

/** The two names a refusal gives, as it gives them. */
const named = (why: string): readonly [string, string] | undefined => {
  const found = /^refused: "([^"]+)" would run \d+ px from "([^"]+)" for /u.exec(why);
  return found?.[1] === undefined || found[2] === undefined ? undefined : [found[1], found[2]];
};

export const lineMended: Scenario = {
  name: "lines-crowded-line-is-refused-then-mended",
  covers: ["lines"],
  about:
    "The person pulled an arrow down until it lies about 20 px above where the next one will run. That arrow is refused once, with both named, how close and how long, and one change. The agent makes that change and the arrow is drawn.",
  expect: { ...NOTHING, refusals: 1 },
  // Refused once and only once, the change named is enough, no reason written, and the board ends
  // with none of the lines too close. The person's drag cuts the first arrow loose, which leaves
  // one loose arrow with its words off it, and one of the ten things asked for (that arrow, by
  // its ends) no longer there as asked: those limits are what the setup costs, not the rule's.
  limits: { refusals: 1, refused_in_a_row: 1, reasons_given: 0, refusals_missing: 0, never_share: 0.1, loose_arrows: 1, words_off_arrow: 1 },
  async play(run) {
    await lay(run);
    const first = await run.tool("say", { text: "The cache reads the price list.", draw: [ARROW] });
    const why = text(first["error"]);
    const again = mended(why);
    await run.tool("say", { text: "The cache reads the price list.", draw: again });
    if (again.length > 0) await run.until(() => run.has("reads"), 30_000);
    await patiently(run, 2_000);
    await run.tool("look", {});
  },
};

export const lineReason: Scenario = {
  name: "lines-crowded-line-with-a-reason",
  covers: ["lines"],
  about:
    "The same arrow, refused once. The agent writes why it has to run that close, naming the two lines as the refusal does, and the arrow is drawn. One refusal, one reason.",
  expect: { ...NOTHING, refusals: 1, reasons: 1 },
  // Refused once, one reason written, the arrow drawn. The two lines are close on purpose, so
  // they are the one pair allowed to run side by side, along their 300 px. The same three limits
  // as above are what the person's drag costs.
  limits: { close_pairs: 1, close_px: 300, refusals: 1, refused_in_a_row: 1, reasons_given: 1, reasons_missing: 0, refusals_missing: 0, never_share: 0.1, loose_arrows: 1, words_off_arrow: 1 },
  async play(run) {
    await lay(run);
    const first = await run.tool("say", { text: "The cache reads the price list.", draw: [ARROW] });
    const pair = named(text(first["error"]));
    await run.tool("say", {
      text: "The cache reads the price list.",
      draw: [ARROW],
      on_purpose: pair === undefined ? [] : [{ things: [...pair], why: "the two lines belong side by side, and there is no room to part them" }],
    });
    await run.until(() => run.has("reads"), 30_000);
    await patiently(run, 2_000);
    await run.tool("look", {});
  },
};
