// The person's things changed on their say, with the real editor: one step to undo, and theirs wins.
import { expect, test, type Page } from "@playwright/test";

import { tone, type FakeApp } from "../dev/fake-app.mjs";
import { parseToApp } from "../src/protocol/parse";
import type { Change, Mark, WireElement } from "../src/protocol/messages";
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

/** Everything that shows: place, size, colour, words and ties of each element. */
const looks = (app: FakeApp): string[] =>
  [...board(app).values()]
    .flatMap((element) => {
      if (element === undefined) return [];
      const number = (field: string): number => Math.round(Number(element[field] ?? 0));
      const tie = (field: string): unknown => {
        const end: unknown = element[field];
        return typeof end === "object" && end !== null && "elementId" in end ? end.elementId : null;
      };
      const listed: unknown[] = Array.isArray(element["points"]) ? element["points"] : [];
      const points = listed.map((point) => (Array.isArray(point) ? [Math.round(Number(point[0])), Math.round(Number(point[1]))] : null));
      return [
        JSON.stringify([
          element.id,
          number("x"),
          number("y"),
          number("width"),
          number("height"),
          element["backgroundColor"],
          element["strokeColor"],
          element["text"] ?? null,
          points,
          tie("startBinding"),
          tie("endBinding"),
          element["frameId"] ?? null,
        ]),
      ];
    })
    .toSorted();

const agentBox = (shape: string, left: number, top: number, label: string): Mark => ({
  shape,
  kind: "box",
  x: left,
  y: top,
  width: 160,
  height: 90,
  label,
  colour: "yellow",
});

const agentArrow = (shape: string, from: string, to: string, a: [number, number], b: [number, number]): Mark => ({
  shape,
  kind: "arrow",
  x: a[0],
  y: a[1],
  width: Math.abs(b[0] - a[0]),
  height: Math.abs(b[1] - a[1]),
  label: "",
  colour: "plain",
  points: [
    [0, 0],
    [b[0] - a[0], b[1] - a[1]],
  ],
  from,
  to,
});

const speak = (app: FakeApp, sentence: number, strokes: object[], ms = 500): void => {
  app.send({ type: "say", sentence, text: "Done.", rate: 24_000, words: [], length_ms: ms, strokes });
  app.voice(sentence, tone(ms, 24_000));
  app.send({ type: "say_done", sentence });
};

const agentDraws = async (app: FakeApp, sentence: number, marks: Mark[]): Promise<void> => {
  const each = 500 / marks.length;
  speak(app, sentence, marks.map((mark, i) => ({ act: "draw", mark, start_ms: i * each, end_ms: (i + 1) * each })));
  await expect.poll(() => marks.every((mark) => board(app).get(mark.shape) !== undefined)).toBe(true);
  await waitFor(app, "played", sentence);
};

const together = (app: FakeApp, sentence: number, changes: Change[], also: Mark[], ms = 600): void => {
  speak(app, sentence, [{ act: "adjust", shape: `a${String(sentence)}`, changes, also, start_ms: 0, end_ms: ms }], ms);
};

const same = async (app: FakeApp, wanted: string[]): Promise<void> => {
  await expect.poll(() => looks(app)).toEqual(wanted);
};

/** Their box, the agent's box, and the agent's arrow from one to the other; then theirs is moved
 * down and the arrow with it. */
const tiedPair = async (page: Page, app: FakeApp) => {
  const mine = await rectangle(page, app, 300, 250);
  const api = agentBox("s1", 700, 250, "API");
  const line = agentArrow("s2", mine, "s1", [466, 300], [694, 300]);
  await agentDraws(app, 1, [api, line]);
  await page.waitForTimeout(400);
  const before = looks(app);
  const moved = agentArrow("s2", mine, "s1", [466, 500], [694, 320]);
  together(app, 2, [{ id: mine, at: [300, 450] }], [moved]);
  await waitFor(app, "played", 2);
  await expect.poll(() => x(app, mine)).toBe(300);
  await page.waitForTimeout(400);
  return { mine, api, before, after: looks(app) };
};

onCall("the agent's arrow goes back and forth with their box, and stays the agent's", async (page, app) => {
  const { before, after, api } = await tiedPair(page, app);
  expect(after).not.toEqual(before);
  await undo(page);
  await same(app, before);
  await redo(page);
  await same(app, after);
  await undo(page);
  await same(app, before);
  expect(received(app, "drawn").flatMap((m) => m.stepped ?? []).map((s) => s.back)).toEqual([true, false, true]);
  // It is still the agent's to move.
  speak(app, 3, [{ act: "move", shape: "m1", mark: { ...api, x: 800 }, also: [], start_ms: 0, end_ms: 400 }]);
  await waitFor(app, "played", 3);
  await expect.poll(() => x(app, "s1")).toBe(800);
});

onCall("tidying theirs with the agent's is undone in one press", async (page, app) => {
  const one = await rectangle(page, app, 300, 200);
  const two = await rectangle(page, app, 560, 215);
  await page.keyboard.press("a");
  await drag(page, [466, 250], [554, 260]);
  await page.keyboard.press("Escape");
  const [a, b] = [agentBox("s1", 310, 420, "A"), agentBox("s2", 590, 450, "B")];
  await agentDraws(app, 1, [a, b, agentArrow("s3", "s1", "s2", [476, 465], [584, 495])]);
  await page.waitForTimeout(400);
  const before = looks(app);
  together(
    app,
    2,
    [
      { id: one, at: [300, 200] },
      { id: two, at: [560, 200] },
    ],
    [
      { ...a, x: 300, y: 400 },
      { ...b, x: 560, y: 400 },
      agentArrow("s3", "s1", "s2", [466, 445], [554, 445]),
    ],
  );
  await waitFor(app, "played", 2);
  await expect.poll(() => x(app, "s2")).toBe(560);
  await page.waitForTimeout(400);
  await undo(page);
  await same(app, before);
});

onCall("after an undo the reloaded page shows what was on screen", async (page, app) => {
  const { mine, before, api } = await tiedPair(page, app);
  await undo(page);
  await same(app, before);
  const theirs = board(app).get(mine);
  await page.reload();
  await joinCall(page, app);
  const line = agentArrow("s2", mine, "s1", [466, 300], [694, 300]);
  app.send({ type: "board", shapes: [api, line, ...(theirs === undefined ? [] : [theirs])] });
  await page.waitForTimeout(800);
  await same(app, before);
});

onCall("an undo while the agent draws takes back only the last whole change", async (page, app) => {
  const mine = await rectangle(page, app, 300, 300);
  const was = x(app, mine) ?? 0;
  adjust(app, 1, [{ id: mine, at: [was + 300, 300] }]);
  await waitFor(app, "played");
  await expect.poll(() => x(app, mine)).toBe(was + 300);
  speak(app, 2, [{ act: "draw", mark: agentBox("s1", 300, 500, "Queue"), start_ms: 0, end_ms: 2_500 }], 2_500);
  await page.waitForTimeout(900);
  await undo(page);
  await expect.poll(() => x(app, mine)).toBe(was);
  await waitFor(app, "played", 2);
  await expect.poll(() => board(app).get("s1")?.["width"]).toBe(160);
});

onCall("an undo while a second change runs leaves what it undid", async (page, app) => {
  const mine = await rectangle(page, app, 300, 300);
  const second = await rectangle(page, app, 300, 500);
  const [was, other] = [x(app, mine) ?? 0, x(app, second) ?? 0];
  adjust(app, 1, [{ id: mine, at: [was + 200, 300] }]);
  await waitFor(app, "played");
  await expect.poll(() => x(app, mine)).toBe(was + 200);
  adjust(app, 2, [{ id: mine, at: [was + 400, 300] }, { id: second, at: [other + 400, 500] }], 3_000);
  await page.waitForTimeout(900);
  await undo(page);
  await waitFor(app, "played", 2);
  await expect.poll(() => x(app, second)).toBe(other + 400);
  expect(x(app, mine)).toBe(was);
  expect(received(app, "drawn").at(-1)?.left).toEqual([mine]);
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 780 }, hasTouch: true, isMobile: true });

  onCall("the undo button takes a change back", async (page, app) => {
    const api = agentBox("s1", 60, 200, "API");
    await agentDraws(app, 1, [api]);
    await page.getByRole("button", { name: "Rectangle" }).or(page.locator('[data-testid="toolbar-rectangle"]')).first().click({ force: true });
    await drag(page, [60, 400], [220, 480]);
    await expect.poll(() => [...board(app).values()].filter((e) => e?.type === "rectangle").length).toBe(2);
    const mine = [...board(app).keys()].find((id) => id !== "s1" && board(app).get(id)?.type === "rectangle") ?? "";
    const was = x(app, mine) ?? 0;
    adjust(app, 2, [{ id: mine, at: [was + 100, 400] }]);
    await waitFor(app, "played", 2);
    await expect.poll(() => x(app, mine)).toBe(was + 100);
    await page.getByRole("button", { name: "Undo" }).click();
    await expect.poll(() => x(app, mine)).toBe(was);
  });
});

onCall("a box moved out of their frame leaves it, and undo puts it back in", async (page, app) => {
  const mine = await rectangle(page, app, 320, 320);
  await page.keyboard.press("f");
  await drag(page, [280, 280], [540, 480]);
  await expect.poll(() => board(app).get(mine)?.["frameId"]).toBeTruthy();
  await page.keyboard.press("Escape");
  await page.waitForTimeout(400);
  const before = looks(app);
  const was = x(app, mine) ?? 0;
  adjust(app, 1, [{ id: mine, at: [was + 500, 320] }]);
  await waitFor(app, "played");
  await expect.poll(() => board(app).get(mine)?.["frameId"]).toBeNull();
  await undo(page);
  await same(app, before);
});

onCall("a loose arrow is given its new way and tied, and undo lets it go again", async (page, app) => {
  const one = await rectangle(page, app, 300, 300);
  const two = await rectangle(page, app, 600, 420);
  await page.keyboard.press("a");
  await drag(page, [472, 380], [590, 430]);
  await page.keyboard.press("Escape");
  const arrow = (): WireElement | undefined => [...board(app).values()].find((e) => e?.type === "arrow");
  await expect.poll(arrow).toBeDefined();
  await page.waitForTimeout(400);
  const before = looks(app);
  const id = arrow()?.id ?? "";
  adjust(app, 1, [
    { id: two, at: [600, 300] },
    { id, at: [464, 350], points: [[0, 0], [132, 0]], ends: [one, two] },
  ]);
  await waitFor(app, "played");
  await expect.poll(() => [x(app, id), arrow()?.["y"]]).toEqual([464, 350]);
  await undo(page);
  await same(app, before);
});
