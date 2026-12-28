// The person's things changed on their say, with the real editor: one step to undo, and theirs wins.
import { expect, test, type Page } from "@playwright/test";

import { tone, type FakeApp } from "../dev/fake-app.mjs";
import { parseToApp } from "../src/protocol/parse";
import type { Change, WireElement } from "../src/protocol/messages";
import { joinCall, open, received, waitFor } from "./support";

type Body = (page: Page, app: FakeApp) => Promise<void>;

const onCall = (name: string, body: Body): void => {
  test(name, async ({ page }) => {
    const { app, problems } = await open(page);
    try {
      await joinCall(page, app);
      await body(page, app);
      expect(problems).toEqual([]);
    } finally {
      await app.close();
    }
  });
};

/** Each element as the page last said it is, and undefined once it said it went. */
const board = (app: FakeApp): Map<string, WireElement | undefined> => {
  const found = new Map<string, WireElement | undefined>();
  for (const raw of app.messages) {
    const message = parseToApp(raw);
    if (message?.type !== "shapes" && message?.type !== "drawn") continue;
    for (const each of message.changed) found.set(each.id, each);
    for (const id of message.removed) found.set(id, undefined);
  }
  return found;
};

const x = (app: FakeApp, id: string): number | undefined => {
  const value = board(app).get(id)?.["x"];
  return typeof value === "number" ? Math.round(value) : undefined;
};

const drag = async (page: Page, from: [number, number], to: [number, number]): Promise<void> => {
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(...to, { steps: 12 });
  await page.mouse.up();
};

/** The person draws a rectangle, and the page says which it is. */
const rectangle = async (page: Page, app: FakeApp, left: number, top: number): Promise<string> => {
  const seen = new Set(board(app).keys());
  await page.keyboard.press("Escape");
  await page.keyboard.press("r");
  await drag(page, [left, top], [left + 160, top + 100]);
  const fresh = (): string | undefined => [...board(app).keys()].find((id) => !seen.has(id));
  await expect.poll(fresh).toBeDefined();
  await page.keyboard.press("Escape");
  return fresh() ?? "";
};

const adjust = (app: FakeApp, sentence: number, changes: Change[], ms = 600): void => {
  const stroke = { act: "adjust", shape: `a${String(sentence)}`, changes, also: [], start_ms: 0, end_ms: ms };
  app.send({ type: "say", sentence, text: "Done.", rate: 24_000, words: [], length_ms: ms, strokes: [stroke] });
  app.voice(sentence, tone(ms, 24_000));
  app.send({ type: "say_done", sentence });
};

const undo = (page: Page): Promise<void> => page.keyboard.press("ControlOrMeta+z");
const redo = (page: Page): Promise<void> => page.keyboard.press("ControlOrMeta+Shift+z");

onCall("a change to their box is one step to undo and redo", async (page, app) => {
  const mine = await rectangle(page, app, 300, 300);
  const was = x(app, mine) ?? 0;
  adjust(app, 1, [{ id: mine, at: [was + 300, 300], size: [220, 100], colour: "blue" }]);
  await waitFor(app, "drawn");
  await expect.poll(() => x(app, mine)).toBe(was + 300);
  expect(board(app).get(mine)?.["backgroundColor"]).toBe("#a5d8ff");
  await undo(page);
  await expect.poll(() => x(app, mine)).toBe(was);
  expect(board(app).get(mine)?.["backgroundColor"]).toBe("transparent");
  await redo(page);
  await expect.poll(() => x(app, mine)).toBe(was + 300);
});

onCall("a box they draw while a change runs is a step of its own", async (page, app) => {
  const mine = await rectangle(page, app, 300, 300);
  const was = x(app, mine) ?? 0;
  adjust(app, 1, [{ id: mine, at: [was + 300, 300] }], 3_000);
  await page.waitForTimeout(800);
  const other = await rectangle(page, app, 300, 500);
  await waitFor(app, "played");
  await expect.poll(() => x(app, mine)).toBe(was + 300);

  const state = (): string => `${x(app, mine) === was ? "back" : "moved"} ${board(app).get(other) === undefined ? "gone" : "there"}`;
  await undo(page);
  await expect.poll(state).not.toBe("moved there");
  // Whichever came last goes first, and only that.
  expect(["back there", "moved gone"]).toContain(state());
  await undo(page);
  await expect.poll(state).toBe("back gone");
  await redo(page);
  await redo(page);
  await expect.poll(state).toBe("moved there");
});

onCall("what they are pressing on stays where it is, and the app is told", async (page, app) => {
  const mine = await rectangle(page, app, 300, 300);
  const second = await rectangle(page, app, 300, 500);
  const [was, other] = [x(app, mine) ?? 0, x(app, second) ?? 0];
  await page.mouse.move(was + 1, 340);
  await page.mouse.down();
  adjust(app, 1, [{ id: mine, at: [was + 300, 300] }, { id: second, at: [other + 300, 500] }]);
  await waitFor(app, "played");
  await page.mouse.up();
  await expect.poll(() => x(app, second)).toBe(other + 300);
  expect(x(app, mine)).toBe(was);
  expect(received(app, "drawn").at(-1)?.left).toEqual([mine]);
});

onCall("a change cut off halfway goes back, and leaves nothing to undo", async (page, app) => {
  const mine = await rectangle(page, app, 300, 300);
  const was = x(app, mine) ?? 0;
  adjust(app, 1, [{ id: mine, at: [was + 300, 300] }], 6_000);
  await page.waitForTimeout(1_500);
  app.send({ type: "stop", sentence: 1 });
  await waitFor(app, "stopped");
  await expect.poll(() => x(app, mine)).toBe(was);
  // The one step there is, is their own drawing.
  await undo(page);
  await expect.poll(() => board(app).get(mine)).toBeUndefined();
});

onCall("erasing their box lets their arrow go, and undo brings back both", async (page, app) => {
  const mine = await rectangle(page, app, 300, 300);
  await page.keyboard.press("a");
  await drag(page, [466, 350], [700, 350]);
  const arrow = (): WireElement | undefined => [...board(app).values()].find((e) => e?.type === "arrow");
  await expect.poll(() => arrow()?.["startBinding"]).toBeTruthy();
  await page.keyboard.press("Escape");
  adjust(app, 1, [{ id: mine, erase: true }]);
  await waitFor(app, "drawn");
  await expect.poll(() => board(app).get(mine)).toBeUndefined();
  await expect.poll(() => arrow()?.["startBinding"]).toBeNull();
  await undo(page);
  await expect.poll(() => board(app).get(mine)).toBeDefined();
  await expect.poll(() => arrow()?.["startBinding"]).toBeTruthy();
  expect(received(app, "drawn").length).toBeGreaterThan(0);
});
