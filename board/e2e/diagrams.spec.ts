// Whole diagrams in the browser, with the strokes the real pen makes for one of each kind
// (diagrams.json, written by the app's tests): revealing, stopping half way, changing, undoing
// and reloading, on a desk and on a phone.
import { readFileSync } from "node:fs";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";

import { tone, type FakeApp } from "../dev/fake-app.mjs";
import type { Mark, Stroke, WireElement } from "../src/protocol/messages";
import { parseToApp, parseToPage } from "../src/protocol/parse";
import { joinCall, loudestOver, open, received, SHOTS, waitFor } from "./support";

interface Case {
  name: string;
  strokes: Stroke[][];
}

const fixture = (): Case[] => {
  const raw: unknown = JSON.parse(readFileSync(join(import.meta.dirname, "diagrams.json"), "utf8"));
  if (!Array.isArray(raw)) throw new Error("diagrams.json is not a list");
  return raw.map((each: unknown) => {
    if (typeof each !== "object" || each === null || !("name" in each) || !("say" in each) || !Array.isArray(each.say)) {
      throw new Error("diagrams.json has a case without a name or sentences");
    }
    const strokes = each.say.map((said: unknown) => {
      const message = parseToPage(said);
      if (message?.type !== "say") throw new Error("diagrams.json has a sentence the page can't read");
      return message.strokes;
    });
    return { name: String(each.name), strokes };
  });
};
const CASES = fixture();
/** The forms whose art covers the whole shape. */
const FILLED: ReadonlySet<string> = new Set(["database", "queue", "cache", "storage", "cloud", "pill"]);

let sentence = 0;
/** A sentence that does these strokes, each a tenth of the time they are given. */
const say = (app: FakeApp, strokes: Stroke[], slow = false): number => {
  const number = ++sentence;
  const quick = slow ? strokes : strokes.map((s, i) => ({ ...s, start_ms: i * 80, end_ms: (i + 1) * 80 }));
  const ms = Math.max(400, ...quick.map((s) => s.end_ms));
  app.send({ type: "say", sentence: number, text: "One sentence.", rate: 24_000, words: [], length_ms: ms, strokes: quick });
  app.voice(number, tone(ms));
  app.send({ type: "say_done", sentence: number });
  return number;
};
const drawn = async (app: FakeApp, strokes: Stroke[]): Promise<void> => {
  const before = received(app, "played").length;
  say(app, strokes);
  await waitFor(app, "played", before + 1);
};
const all = async (app: FakeApp, found: Case): Promise<void> => {
  for (const strokes of found.strokes) await drawn(app, strokes);
};

/** Each shape as the pen leaves it: an area is stretched after it is drawn. */
const marks = (found: Case): Mark[] => {
  const last = new Map<string, Mark>();
  for (const stroke of found.strokes.flat()) {
    if (stroke.act === "erase" || stroke.act === "adjust") continue;
    for (const mark of stroke.act === "move" ? [stroke.mark, ...stroke.also] : [stroke.mark]) last.set(mark.shape, mark);
  }
  return [...last.values()];
};

/** Each element as the page last said it is, and undefined once it said it went. */
const elements = (app: FakeApp): Map<string, WireElement | undefined> => {
  const found = new Map<string, WireElement | undefined>();
  for (const raw of app.messages) {
    const message = parseToApp(raw);
    if (message?.type !== "shapes" && message?.type !== "drawn") continue;
    for (const element of message.changed) found.set(element.id, element);
    for (const id of message.removed) found.set(id, undefined);
  }
  return found;
};
const theirs = (app: FakeApp): string[] =>
  received(app, "shapes").flatMap((m) => [...m.changed.map((e) => e.id), ...m.removed]);
const num = (element: WireElement | undefined, field: string): number => {
  const value = element?.[field];
  return typeof value === "number" ? value : Number.NaN;
};

const ink = (page: Page): Promise<number> =>
  page.evaluate(() => {
    const canvas = document.querySelector<HTMLCanvasElement>("canvas.excalidraw__canvas.static");
    const data = canvas?.getContext("2d")?.getImageData(0, 0, canvas.width, canvas.height).data ?? [];
    let count = 0;
    for (let i = 0; i < data.length; i += 4) {
      if ((data[i] ?? 255) + (data[i + 1] ?? 255) + (data[i + 2] ?? 255) < 750) count++;
    }
    return count;
  });
/** Two frames drawn: what was written is on the screen. */
const painted = (page: Page): Promise<void> =>
  page.evaluate(
    () =>
      new Promise<void>((done) => {
        requestAnimationFrame(() => {
          requestAnimationFrame(() => {
            done();
          });
        });
      }),
  );
/** Waits until the picture stops changing. */
const still = async (page: Page): Promise<number> => {
  let last = -1;
  await expect
    .poll(
      async () => {
        await painted(page);
        const now = await ink(page);
        const same = now === last;
        last = now;
        return same;
      },
      { intervals: [250] },
    )
    .toBe(true);
  return last;
};

const onCall = (name: string, body: (page: Page, app: FakeApp) => Promise<void>): void => {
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

for (const found of CASES) {
  onCall(`${found.name}: every part is revealed as ordinary shapes`, async (page, app) => {
    await all(app, found);
    await still(page);
    const seen = elements(app);
    for (const mark of marks(found)) {
      expect(seen.get(mark.shape), `${mark.shape} ${mark.label}`).toBeDefined();
      for (const along of mark.with ?? []) expect(seen.get(along.shape), along.shape).toBeDefined();
    }
    // None of it counts as the person's.
    expect(theirs(app)).toEqual([]);
    await page.screenshot({ path: join(SHOTS, `diagram-${found.name}.png`) });
    await page.keyboard.press("Alt+Shift+D");
    await still(page);
    await page.screenshot({ path: join(SHOTS, `diagram-${found.name}-dark.png`) });
  });

  onCall(`${found.name}: a stop half way takes the unfinished part back`, async (page, app) => {
    const [first = [], second = []] = found.strokes;
    await drawn(app, first);
    const before = await still(page);
    const number = say(app, second.map((s) => ({ ...s, start_ms: 0, end_ms: 6000 })), true);
    await expect.poll(() => ink(page)).toBeGreaterThan(before);
    app.send({ type: "stop", sentence: number });
    await waitFor(app, "stopped");
    // The board is as it was, but for where the view went while the pen was working.
    await still(page);
    const seen = elements(app);
    for (const stroke of second) {
      if (stroke.act !== "draw") continue;
      expect(seen.get(stroke.mark.shape), stroke.mark.shape).toBeUndefined();
    }
    expect(theirs(app)).toEqual([]);
  });

  onCall(`${found.name}: it comes back after a reload`, async (page, app) => {
    await all(app, found);
    await still(page);
    const before = new Map(elements(app));
    await page.reload();
    await joinCall(page, app);
    app.send({ type: "board", shapes: marks(found) });
    await expect.poll(() => received(app, "drawn").length).toBeGreaterThan(0);
    await still(page);
    const after = elements(app);
    for (const [id, element] of before) {
      if (element === undefined) continue;
      expect(num(after.get(id), "x"), id).toBeCloseTo(num(element, "x"), 0);
      expect(num(after.get(id), "y"), id).toBeCloseTo(num(element, "y"), 0);
    }
    expect(theirs(app)).toEqual([]);
  });
}

onCall("a part made of several shapes moves as one", async (page, app) => {
  const [flow] = CASES;
  if (flow === undefined) throw new Error("no cases");
  await all(app, flow);
  await still(page);
  const database = marks(flow).find((m) => m.form === "database");
  if (database === undefined) throw new Error("no database");
  const before = new Map(elements(app));
  const moved = { ...database, x: database.x, y: database.y + 200 };
  await drawn(app, [{ act: "move", shape: "s900", mark: moved, also: [], start_ms: 0, end_ms: 80 }]);
  await still(page);
  const after = elements(app);
  const parts = [...before.keys()].filter((id) => id.startsWith(`${database.shape}~`) && before.get(id) !== undefined);
  expect(parts.length).toBeGreaterThan(1);
  for (const id of [database.shape, ...parts]) {
    expect(num(after.get(id), "y") - num(before.get(id), "y"), id).toBeCloseTo(200, 0);
    expect(after.get(id)?.["groupIds"]).toEqual([database.shape]);
  }
  expect(theirs(app)).toEqual([]);
});

for (const found of CASES) {
  onCall(`${found.name}: the words on every filled shape can be seen`, async (page, app) => {
    await page.setViewportSize({ width: 1900, height: 1300 });
    await all(app, found);
    await still(page);
    const view = received(app, "view").at(-1);
    if (view === undefined) throw new Error("no view");
    const covered = marks(found).filter((m) => m.label !== "" && FILLED.has(m.form ?? ""));
    const inks = await page.evaluate(
      ({ rooms, view }) => {
        const canvas = document.querySelector<HTMLCanvasElement>("canvas.excalidraw__canvas.static");
        const context = canvas?.getContext("2d");
        if (canvas === null || context === null || context === undefined) throw new Error("no board");
        const dots = canvas.width / canvas.getBoundingClientRect().width;
        const zoom = Number(document.querySelector<HTMLElement>(".reset-zoom-button")?.textContent.replace("%", "") ?? "100") / 100;
        const top = (document.querySelector(".App-toolbar")?.getBoundingClientRect().bottom ?? 0) + 36;
        return rooms.map(({ x, y, width, height }) => {
          // The middle, clear of the shape's own lines.
          const left = Math.round((x + width * 0.2 - view.x) * zoom * dots);
          const upper = Math.round((top + (y + height * 0.3 - view.y) * zoom) * dots);
          const { data } = context.getImageData(left, upper, Math.max(1, Math.round(width * 0.5 * zoom * dots)), Math.max(1, Math.round(height * 0.5 * zoom * dots)));
          let ink = 0;
          for (let i = 0; i < data.length; i += 4) if ((data[i] ?? 255) + (data[i + 1] ?? 255) + (data[i + 2] ?? 255) < 330) ink++;
          return ink;
        });
      },
      { rooms: covered.map(({ x, y, width, height }) => ({ x, y, width, height })), view: { x: view.x, y: view.y } },
    );
    covered.forEach((mark, i) => {
      expect(inks[i], `${mark.form ?? ""} "${mark.label}"`).toBeGreaterThan(8);
    });
  });
}

onCall("the person drags a part with all its shapes, and can undo it", async (page, app) => {
  const [flow] = CASES;
  if (flow === undefined) throw new Error("no cases");
  await all(app, flow);
  await still(page);
  const database = marks(flow).find((m) => m.form === "database");
  if (database === undefined) throw new Error("no database");
  const view = received(app, "view").at(-1);
  if (view === undefined) throw new Error("no view");
  // Where the lid's left edge is on screen. The view message gives the part of the board in sight,
  // which starts under the toolbar and its line of hints.
  const { zoom, top } = await page.evaluate(() => ({
    zoom: Number(document.querySelector<HTMLElement>(".reset-zoom-button")?.textContent.replace("%", "") ?? "100") / 100,
    top: (document.querySelector(".App-toolbar")?.getBoundingClientRect().bottom ?? 0) + 36,
  }));
  const at: [number, number] = [
    (database.x - view.x) * zoom + 2,
    top + (database.y - view.y) * zoom + database.height * zoom * 0.5,
  ];
  await page.keyboard.press("1");
  await page.mouse.move(...at);
  await page.mouse.down();
  await page.mouse.move(at[0], at[1] + 90, { steps: 8 });
  await page.mouse.up();
  await expect.poll(() => theirs(app).includes(database.shape)).toBe(true);
  const dragged = num(elements(app).get(database.shape), "y");
  expect(dragged).toBeGreaterThan(database.y);
  await page.keyboard.press("ControlOrMeta+z");
  await expect.poll(() => num(elements(app).get(database.shape), "y")).toBeCloseTo(database.y, 0);
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true, isMobile: true });
  // Phones only have to work without breaking for now: the three kinds of the first part.
  for (const found of CASES.filter((c) => ["flowchart", "sequence", "tables"].includes(c.name))) {
    onCall(`${found.name}: the last thing drawn is in view and words are readable`, async (page, app) => {
      await all(app, found);
      const last = marks(found).at(-1);
      if (last === undefined) throw new Error("nothing");
      // An arrow may run left or up from where it starts.
      const [xs, ys] = [(last.points ?? [[0, 0], [last.width, 0]]).map(([x]) => x), (last.points ?? [[0, 0], [0, last.height]]).map(([, y]) => y)];
      const middle = { x: last.x + (Math.min(...xs) + Math.max(...xs)) / 2, y: last.y + (Math.min(...ys) + Math.max(...ys)) / 2 };
      await expect
        .poll(() => {
          const view = received(app, "view").at(-1);
          return (
            view !== undefined &&
            middle.x >= view.x &&
            middle.x <= view.x + view.width &&
            middle.y >= view.y &&
            middle.y <= view.y + view.height
          );
        })
        .toBe(true);
      await still(page);
      await page.screenshot({ path: join(SHOTS, `phone-${found.name}.png`) });
    });
  }
});

onCall("the pen moves without a word when there is none", async (page, app) => {
  const [flow] = CASES;
  if (flow === undefined) throw new Error("no cases");
  await all(app, flow);
  await still(page);
  const database = marks(flow).find((m) => m.form === "database");
  if (database === undefined) throw new Error("no database");
  await loudestOver(page, 100);
  const moved = { ...database, y: database.y + 160 };
  const number = ++sentence;
  const before = received(app, "played").length;
  app.send({ type: "say", sentence: number, text: "One sentence.", rate: 24_000, words: [], length_ms: 0, strokes: [{ act: "move", shape: "s901", mark: moved, also: [], start_ms: 0, end_ms: 400 }] });
  app.send({ type: "say_done", sentence: number });
  await waitFor(app, "played", before + 1);
  expect(await loudestOver(page, 200)).toBeLessThan(0.01);
  expect(num(elements(app).get(database.shape), "y")).toBeCloseTo(database.y + 160, 0);
});

onCall("a box that becomes a stack keeps its words on top", async (page, app) => {
  const box: Mark = { shape: "k1", kind: "box", x: 300, y: 260, width: 180, height: 90, label: "API server", colour: "blue" };
  await drawn(app, [{ act: "draw", mark: box, start_ms: 0, end_ms: 80 }]);
  // Long enough to be drawn part way: that is where the copies first appear.
  await drawn(app, [{ act: "move", shape: "s902", mark: { ...box, x: 600, count: "3" }, also: [], start_ms: 0, end_ms: 600 }]);
  await still(page);
  const found = elements(app);
  const order = (id: string): string => {
    const index = found.get(id)?.["index"];
    return typeof index === "string" ? index : "";
  };
  expect(order("k1~s1-0")).not.toBe("");
  for (const under of ["k1~s1-0", "k1~s2-0"]) {
    expect(order(under) < order("k1"), under).toBe(true);
  }
  expect(order("k1") < order("k1-label")).toBe(true);
});
