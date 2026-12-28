// Each kind the agent draws, a stop in the middle of each, moves, undo, reconnecting, what the page
// tells the app about the board, and the phone.
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";

import { tone, type FakeApp } from "../dev/fake-app.mjs";
import type { Mark, Stroke, WireElement } from "../src/protocol/messages";
import { parseToApp } from "../src/protocol/parse";
import { inked, joinCall, open, received, SHOTS, waitFor } from "./support";

type Body = (page: Page, app: FakeApp) => Promise<void>;

/** A joined page on a fake app, closed afterwards, with nothing gone wrong. */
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

const mark = (shape: string, kind: Mark["kind"], x: number, y: number, more: Partial<Mark> = {}): Mark => ({
  shape,
  kind,
  x,
  y,
  width: 180,
  height: 90,
  label: "",
  colour: "blue",
  ...more,
});
const api = mark("s1", "box", 300, 260, { label: "API" });
const queue = mark("s2", "box", 640, 260, { label: "Queue", colour: "yellow" });
const link = mark("s3", "arrow", 486, 305, {
  width: 148,
  height: 0,
  points: [[0, 0], [148, 0]],
  from: "s1",
  to: "s2",
  label: "jobs",
  colour: "plain",
});

const EACH: readonly Mark[] = [
  mark("k1", "box", 300, 200, { label: "Box" }),
  mark("k2", "circle", 560, 200, { label: "Circle", width: 180, height: 110 }),
  mark("k3", "diamond", 820, 190, { label: "Sure?", width: 200, height: 130, colour: "red" }),
  mark("k4", "text", 320, 360, { label: "retry once a day", width: 216, height: 32, colour: "plain" }),
  mark("k5", "arrow", 320, 430, { width: 260, height: 40, points: [[0, 0], [260, 40]], label: "reads" }),
  mark("k6", "line", 640, 430, { width: 260, height: 0, points: [[0, 0], [260, 0]], colour: "green" }),
  mark("k7", "ring", 280, 170, { width: 240, height: 150, colour: "red" }),
  mark("k8", "path", 320, 520, {
    width: 160,
    height: 100,
    points: [[0, 80], [40, 0], [80, 90], [120, 10], [160, 70]],
    colour: "green",
  }),
];

const draws = (marks: readonly Mark[], each = 250): Stroke[] =>
  marks.map((m, i) => ({ act: "draw", mark: m, start_ms: i * each, end_ms: (i + 1) * each }));

let sentence = 0;
/** A sentence of `ms` of sound that does these strokes. */
const say = (app: FakeApp, strokes: Stroke[], ms = Math.max(400, strokes.at(-1)?.end_ms ?? 0)): number => {
  const number = ++sentence;
  app.send({ type: "say", sentence: number, text: "One sentence.", rate: 24_000, words: [], length_ms: ms, strokes });
  app.voice(number, tone(ms));
  app.send({ type: "say_done", sentence: number });
  return number;
};
const drawn = async (app: FakeApp, strokes: Stroke[]): Promise<void> => {
  const before = received(app, "played").length;
  say(app, strokes);
  await waitFor(app, "played", before + 1);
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
const num = (element: WireElement | undefined, field: string): number => {
  const value = element?.[field];
  return typeof value === "number" ? value : Number.NaN;
};
/** What the person changed, by id. */
const theirs = (app: FakeApp): string[] =>
  received(app, "shapes").flatMap((m) => [...m.changed.map((e) => e.id), ...m.removed]);

/** The board's pixels, leaving out the edges where the bars are. */
const board = (page: Page): Promise<{ ink: number; hash: number }> =>
  page.evaluate(() => {
    const canvas = document.querySelector<HTMLCanvasElement>("canvas.excalidraw__canvas.static");
    const data = canvas?.getContext("2d")?.getImageData(0, 0, canvas.width, canvas.height).data ?? [];
    let ink = 0;
    let hash = 0;
    for (let i = 0; i < data.length; i += 4) {
      const [r = 255, g = 255, b = 255] = [data[i], data[i + 1], data[i + 2]];
      if (r + g + b >= 750) continue;
      ink++;
      hash = (hash * 31 + i + r * 7 + g * 3 + b) % 1_000_000_007;
    }
    return { ink, hash };
  });
const settle = (page: Page): Promise<void> => page.waitForTimeout(600);

const tool = async (page: Page, key: string): Promise<void> => {
  await page.keyboard.press("Escape");
  await page.keyboard.press(key);
};
const drag = async (page: Page, from: [number, number], to: [number, number]): Promise<void> => {
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(...to, { steps: 12 });
  await page.mouse.up();
};

onCall("every kind is drawn as an ordinary element", async (page, app) => {
  await drawn(app, draws(EACH));
  await settle(page);
  const found = elements(app);
  expect(EACH.map((m) => found.get(m.shape)?.type)).toEqual([
    "rectangle",
    "ellipse",
    "diamond",
    "text",
    "arrow",
    "line",
    "line",
    "line",
  ]);
  for (const id of ["k1", "k2", "k3", "k5"]) expect(found.get(`${id}-label`)?.type).toBe("text");
  // Words fit inside their shapes.
  for (const id of ["k1", "k2", "k3"]) {
    expect(num(found.get(`${id}-label`), "width")).toBeLessThan(num(found.get(id), "width"));
  }
  // None of it counts as the person's.
  expect(theirs(app)).toEqual([]);
  await page.screenshot({ path: join(SHOTS, "kinds-light.png") });
  await page.keyboard.press("Alt+Shift+D");
  await settle(page);
  await page.screenshot({ path: join(SHOTS, "kinds-dark.png") });
});

for (const each of EACH) {
  onCall(`a stop half way through a ${each.kind} leaves nothing of it`, async (page, app) => {
    const before = await board(page);
    const number = say(app, [{ act: "draw", mark: each, start_ms: 0, end_ms: 4000 }]);
    await expect.poll(async () => (await board(page)).ink).toBeGreaterThan(before.ink);
    app.send({ type: "stop", sentence: number });
    await waitFor(app, "stopped");
    await expect.poll(async () => (await board(page)).ink).toBe(before.ink);
    await settle(page);
    expect(theirs(app)).toEqual([]);
  });
}

const moved = mark("s2", "box", 300, 460, { label: "Queue", colour: "yellow" });
const rerouted = mark("s3", "arrow", 390, 356, {
  width: 0,
  height: 98,
  points: [[0, 0], [0, 98]],
  from: "s1",
  to: "s2",
  label: "jobs",
  colour: "plain",
});
const move: Stroke = { act: "move", shape: "s9", mark: moved, also: [rerouted], start_ms: 0, end_ms: 700 };
const erase: Stroke = { act: "erase", shape: "s10", targets: ["s2", "s3"], start_ms: 0, end_ms: 500 };

onCall("a move takes the box, its words and its arrows", async (page, app) => {
  await drawn(app, draws([api, queue, link]));
  await drawn(app, [move]);
  await settle(page);
  const found = elements(app);
  expect([num(found.get("s2"), "x"), num(found.get("s2"), "y")]).toEqual([300, 460]);
  expect(num(found.get("s2-label"), "y")).toBeGreaterThan(460);
  expect(num(found.get("s3"), "x")).toBe(390);
  expect(found.get("s3")?.["endBinding"]).toMatchObject({ elementId: "s2" });
  expect(theirs(app)).toEqual([]);
});

onCall("the person's arrow follows a box the agent moves, and stays theirs", async (page, app) => {
  await drawn(app, draws([api, queue]));
  await tool(page, "a");
  await drag(page, [900, 560], [730, 340]);
  const arrow = () => [...elements(app).values()].find((e) => e?.type === "arrow");
  await expect.poll(() => arrow()?.["endBinding"]).toMatchObject({ elementId: "s2" });
  const was = { x: num(arrow(), "x"), y: num(arrow(), "y") };
  const reports = theirs(app).length;
  await drawn(app, [{ act: "move", shape: "s9", mark: moved, also: [], start_ms: 0, end_ms: 700 }]);
  await settle(page);
  const points = arrow()?.["points"];
  const end = Array.isArray(points) ? String(points.at(-1)) : "";
  const [dx = 0, dy = 0] = end.split(",").map(Number);
  // The end went where the box went, and the other stayed.
  expect(num(arrow(), "x")).toBeCloseTo(was.x, 0);
  expect(num(arrow(), "y")).toBeCloseTo(was.y, 0);
  expect(was.x + dx).toBeLessThan(520);
  expect(was.y + dy).toBeGreaterThan(440);
  // That was the agent's doing: nothing new counts as the person's change.
  expect(theirs(app)).toHaveLength(reports);
});

onCall("the agent's arrow follows a box the person moves, and stays the agent's", async (page, app) => {
  await drawn(app, draws([api, queue, link]));
  await settle(page);
  await tool(page, "v");
  await drag(page, [660, 280], [660, 460]);
  await expect.poll(() => theirs(app)).toContain("s2");
  await settle(page);
  expect(theirs(app).filter((id) => id.startsWith("s3"))).toEqual([]);
  expect(num(elements(app).get("s3"), "height")).toBeGreaterThan(80);
});

onCall("an erase wipes the thing and its words", async (page, app) => {
  await drawn(app, draws([api, queue, link]));
  await drawn(app, [erase]);
  await settle(page);
  const found = elements(app);
  for (const id of ["s2", "s2-label", "s3", "s3-label"]) expect(found.get(id)).toBeUndefined();
  expect(found.get("s1")).toBeDefined();
  expect(theirs(app)).toEqual([]);
});

for (const [name, stroke] of [
  ["a move", move],
  ["an erase", erase],
] as const) {
  onCall(`a stop half way through ${name} puts it all back`, async (page, app) => {
    await drawn(app, draws([api, queue, link]));
    await settle(page);
    const before = await board(page);
    const number = say(app, [{ ...stroke, end_ms: 4000 }]);
    await expect.poll(async () => (await board(page)).hash).not.toBe(before.hash);
    await page.waitForTimeout(800);
    app.send({ type: "stop", sentence: number });
    await waitFor(app, "stopped");
    await expect.poll(async () => (await board(page)).ink).toBeGreaterThan(before.ink * 0.99);
    await settle(page);
    const found = elements(app);
    expect([num(found.get("s2"), "x"), num(found.get("s2"), "y")]).toEqual([640, 260]);
    expect(num(found.get("s2"), "opacity")).toBe(100);
    expect(theirs(app)).toEqual([]);
  });
}

onCall("a line lost half way through a move gets the app's board back", async (page, app) => {
  await drawn(app, draws([api, queue, link]));
  await settle(page);
  const before = await board(page);
  say(app, [{ ...move, end_ms: 4000 }]);
  await expect.poll(async () => (await board(page)).hash).not.toBe(before.hash);
  app.drop();
  await waitFor(app, "join", 2);
  app.send({ type: "board", shapes: [api, queue, link] });
  await settle(page);
  const found = elements(app);
  expect([num(found.get("s2"), "x"), num(found.get("s2"), "y")]).toEqual([640, 260]);
  await expect.poll(async () => (await board(page)).ink).toBeGreaterThan(before.ink * 0.98);
  expect((await board(page)).ink).toBeLessThan(before.ink * 1.02);
});

onCall("undo takes back only the person's changes", async (page, app) => {
  await drawn(app, draws([api, queue, link]));
  await settle(page);
  const before = await board(page);
  await tool(page, "r");
  await drag(page, [900, 450], [1050, 550]);
  await expect.poll(() => theirs(app).length).toBeGreaterThan(0);
  await drawn(app, [move]);
  await settle(page);
  const after = await board(page);
  await page.keyboard.press("ControlOrMeta+z");
  await settle(page);
  // The person's box is gone; the agent's move stands.
  expect((await board(page)).ink).toBeLessThan(after.ink);
  expect([num(elements(app).get("s2"), "x"), num(elements(app).get("s2"), "y")]).toEqual([300, 460]);
  await page.keyboard.press("ControlOrMeta+z");
  await settle(page);
  expect((await board(page)).ink).toBeGreaterThan(before.ink * 0.9);
  expect(elements(app).get("s2")).toBeDefined();
});

onCall("a picture is made when asked, no larger than it needs to be", async (page, app) => {
  const size = async (id: number, only?: string[]): Promise<[number, number, number]> => {
    const began = Date.now();
    app.send({ type: "look", id, ...(only === undefined ? {} : { parts: [only] }) });
    await expect.poll(() => received(app, "picture").some((m) => m.id === id)).toBe(true);
    const png = Buffer.from(received(app, "picture").find((m) => m.id === id)?.pngs[0] ?? "", "base64");
    if (png.length === 0) return [0, 0, 0];
    expect(png.subarray(1, 4).toString()).toBe("PNG");
    const [width, height] = [png.readUInt32BE(16), png.readUInt32BE(20)];
    console.log(`picture ${String(width)}x${String(height)}, ${String(png.length)} bytes, ${String(Date.now() - began)} ms`);
    return [width, height, png.length];
  };
  expect(await size(5)).toEqual([0, 0, 0]);
  await drawn(app, draws([api, mark("far", "box", 1500, 900, { label: "Far" })]));
  const [width, height] = await size(6);
  expect(Math.max(width, height)).toBe(800);
  // A close-up of one box is its own size, not blown up.
  const [close, tall] = await size(7, ["s1"]);
  expect([close, tall]).toEqual([212, 122]);
  // Nothing was sent that nobody asked for.
  await tool(page, "p");
  await drag(page, [700, 400], [760, 460]);
  await settle(page);
  expect(received(app, "picture")).toHaveLength(3);
});

onCall("a pasted image reaches the app, and comes back after a reload", async (page, app) => {
  await page.evaluate(async () => {
    const canvas = document.createElement("canvas");
    canvas.width = 120;
    canvas.height = 80;
    const pen = canvas.getContext("2d");
    if (pen !== null) {
      pen.fillStyle = "#e03131";
      pen.fillRect(0, 0, 120, 80);
    }
    const blob = await new Promise<Blob | null>((resolve) => {
      canvas.toBlob(resolve);
    });
    if (blob === null) return;
    const data = new DataTransfer();
    data.items.add(new File([blob], "shot.png", { type: "image/png" }));
    const target = document.querySelector(".excalidraw-container");
    target?.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: data }));
  });
  await waitFor(app, "image");
  const [image] = received(app, "image");
  expect(image?.data.startsWith("data:image/png;base64,")).toBe(true);
  await expect.poll(() => [...elements(app).values()].some((e) => e?.type === "image")).toBe(true);
  const element = [...elements(app).values()].find((e) => e?.type === "image");
  expect(element?.["fileId"]).toBe(image?.id);
  await settle(page);
  const before = await board(page);

  await page.reload();
  await joinCall(page, app);
  app.send({ type: "image", id: image?.id, data: image?.data });
  app.send({ type: "board", shapes: [element] });
  await expect.poll(async () => (await board(page)).ink).toBeGreaterThan(before.ink * 0.5);
});

/** The last thing the page said about what can be seen. */
const view = (app: FakeApp) => received(app, "view").at(-1) ?? { x: 0, y: 0, width: 0, height: 0 };
const sees = (app: FakeApp, m: Mark): boolean => {
  const seen = view(app);
  return m.x >= seen.x && m.y >= seen.y && m.x + m.width <= seen.x + seen.width && m.y + m.height <= seen.y + seen.height;
};
/** The bottom of the last board element on screen stays above the call bar. */
const clearOfBars = async (page: Page): Promise<boolean> => {
  const bar = await page.getByRole("group", { name: "Call" }).boundingBox();
  const lowest = await page.evaluate(() => {
    const canvas = document.querySelector<HTMLCanvasElement>("canvas.excalidraw__canvas.static");
    const data = canvas?.getContext("2d")?.getImageData(0, 0, canvas.width, canvas.height).data ?? [];
    const width = canvas?.width ?? 1;
    let last = 0;
    for (let i = 0; i < data.length; i += 4) {
      if ((data[i] ?? 255) + (data[i + 1] ?? 255) + (data[i + 2] ?? 255) < 600) last = Math.floor(i / 4 / width);
    }
    return last / window.devicePixelRatio;
  });
  return lowest < (bar?.y ?? 0);
};

onCall("on a phone the drawing is kept in view, clear of the bars", async (page, app) => {
  await page.setViewportSize({ width: 390, height: 760 });
  await settle(page);
  app.send({ type: "caption", who: "agent", text: "Here is the API, and a long sentence about what it does for you." });
  await drawn(app, draws([api]));
  await settle(page);
  expect(sees(app, api)).toBe(true);
  expect(await clearOfBars(page)).toBe(true);
  await drawn(app, draws([queue, link]));
  const far = mark("s7", "box", 300, 900, { label: "Database" });
  await drawn(app, draws([far]));
  // All of it no longer fits with words this size, so the view follows the pen.
  await expect.poll(() => sees(app, far)).toBe(true);
  await page.screenshot({ path: join(SHOTS, "phone-fit-light.png") });
});

onCall("the view stays put while the person is touching the board", async (page, app) => {
  await drawn(app, draws([api]));
  await settle(page);
  await tool(page, "p");
  await page.mouse.move(900, 500);
  await page.mouse.down();
  const before = view(app);
  await drawn(app, draws([mark("far", "box", 4000, 260, { label: "Far" })]));
  await page.waitForTimeout(500);
  expect(view(app)).toEqual(before);
  await page.mouse.up();
});

test("two fingers move the board and one draws", async ({ browser, browserName }) => {
  test.skip(browserName !== "chromium", "only Chromium lets a test send two fingers");
  const context = await browser.newContext({
    viewport: { width: 390, height: 760 },
    hasTouch: true,
    isMobile: true,
    permissions: ["microphone"],
  });
  const page = await context.newPage();
  const { app, problems } = await open(page);
  try {
    await joinCall(page, app);
    const session = await context.newCDPSession(page);
    const touch = (type: string, points: [number, number][]) =>
      session.send("Input.dispatchTouchEvent", {
        type: type === "start" ? "touchStart" : type === "move" ? "touchMove" : "touchEnd",
        touchPoints: points.map(([x, y], id) => ({ x, y, id })),
      });
    await page.waitForTimeout(500);
    const before = view(app);
    await touch("start", [[120, 300], [240, 300]]);
    for (let y = 300; y <= 420; y += 20) await touch("move", [[120, y], [240, y]]);
    await touch("end", []);
    await page.waitForTimeout(500);
    expect(view(app).y).toBeLessThan(before.y - 60);
    expect(theirs(app)).toEqual([]);

    // Right after a finger has moved the board, Chrome can swallow a tap: it never becomes a click.
    // A person taps again, and so does this.
    await expect(async () => {
      await page.getByTitle(/Draw/).first().tap();
      await expect(page.getByRole("radio", { name: "Draw" })).toBeChecked({ timeout: 1000 });
    }).toPass();
    await touch("start", [[100, 300]]);
    for (let x = 100; x <= 260; x += 20) await touch("move", [[x, 320]]);
    await touch("end", []);
    await expect.poll(() => inked(page, 180, 320), { message: "the stroke is on the board" }).toBeGreaterThan(0);
    await expect.poll(() => received(app, "shapes").flatMap((m) => m.changed.map((e) => e.type))).toEqual(["freedraw"]);
    await page.screenshot({ path: join(SHOTS, "phone-touch.png") });
    expect(problems).toEqual([]);
  } finally {
    await app.close();
    await context.close();
  }
});

/** The last thing the page said of one element. */
const at = (app: FakeApp, id: string): WireElement | undefined => elements(app).get(id);
const arrowOf = (app: FakeApp): WireElement | undefined =>
  [...elements(app).values()].find((e) => e?.type === "arrow" && e.id !== "s3");

/** Draws the two boxes, and an arrow of the person's from empty board to the second. */
const tiedByHand = async (page: Page, app: FakeApp): Promise<void> => {
  await drawn(app, draws([api, queue]));
  await tool(page, "a");
  await drag(page, [900, 560], [730, 340]);
  await expect.poll(() => arrowOf(app)?.["endBinding"]).toMatchObject({ elementId: "s2" });
  await tool(page, "v");
  await settle(page);
};

onCall("a thing taken while it is being wiped is solid again, and stays", async (page, app) => {
  await drawn(app, draws([api, queue]));
  await settle(page);
  await tool(page, "v");
  const before = await board(page);
  say(app, [{ act: "erase", shape: "s10", targets: ["s2"], start_ms: 0, end_ms: 5000 }]);
  await expect.poll(async () => (await board(page)).hash).not.toBe(before.hash);
  await page.waitForTimeout(1500);
  await drag(page, [660, 280], [660, 460]);
  await waitFor(app, "played", 2);
  await expect.poll(() => num(at(app, "s2"), "opacity")).toBe(100);
  expect(theirs(app)).toContain("s2");
  expect(num(at(app, "s2"), "y")).toBeGreaterThan(400);
});

onCall("a stop half way through a move puts their arrow back too", async (page, app) => {
  await tiedByHand(page, app);
  const was = JSON.stringify([at(app, arrowOf(app)?.id ?? "")?.["points"], num(arrowOf(app), "x"), num(arrowOf(app), "y")]);
  const before = await board(page);
  const number = say(app, [{ act: "move", shape: "s9", mark: moved, also: [], start_ms: 0, end_ms: 5000 }]);
  await expect.poll(async () => (await board(page)).hash).not.toBe(before.hash);
  await page.waitForTimeout(1500);
  app.send({ type: "stop", sentence: number });
  await waitFor(app, "stopped");
  await expect
    .poll(() => JSON.stringify([arrowOf(app)?.["points"], num(arrowOf(app), "x"), num(arrowOf(app), "y")]))
    .toBe(was);
  await expect.poll(async () => (await board(page)).hash).toBe(before.hash);
});

onCall("an arrow they take hold of during a move is left to them", async (page, app) => {
  await tiedByHand(page, app);
  say(app, [{ act: "move", shape: "s9", mark: moved, also: [], start_ms: 0, end_ms: 5000 }]);
  await page.waitForTimeout(1000);
  // Pick it up by its free end and put that somewhere else.
  await page.mouse.click(897, 556);
  await drag(page, [900, 560], [980, 640]);
  await waitFor(app, "played", 2);
  await settle(page);
  expect(num(arrowOf(app), "x")).toBeGreaterThan(960);
});

onCall("a move of theirs is not lost when an arrow gets there at the same time", async (page, app) => {
  await drawn(app, draws([api, queue]));
  await settle(page);
  await tool(page, "v");
  say(app, [{ act: "draw", mark: link, start_ms: 0, end_ms: 1500 }]);
  // Held down until the arrow has arrived, so nothing can have been reported before.
  await page.mouse.move(320, 280);
  await page.mouse.down();
  await page.mouse.move(320, 480, { steps: 8 });
  await waitFor(app, "played", 2);
  await page.mouse.up();
  await expect.poll(() => theirs(app)).toContain("s1");
});

onCall("the view stays put while the person types, and after they scroll", async (page, app) => {
  await drawn(app, draws([api]));
  await settle(page);
  await tool(page, "t");
  await page.mouse.click(700, 500);
  await page.keyboard.type("thinking");
  const typing = view(app);
  await drawn(app, draws([mark("far", "box", 4000, 260, { label: "Far" })]));
  await page.waitForTimeout(500);
  expect(view(app)).toEqual(typing);
  await page.keyboard.press("Escape");

  await page.mouse.move(600, 400);
  await page.mouse.wheel(0, 300);
  await expect.poll(() => view(app).y).toBeGreaterThan(typing.y + 200);
  const scrolled = view(app);
  await drawn(app, draws([mark("farther", "box", 6000, 260, { label: "Farther" })]));
  await page.waitForTimeout(500);
  expect(view(app)).toEqual(scrolled);
});

onCall("on a phone words stay readable, and the view doesn't jump about", async (page, app) => {
  await page.setViewportSize({ width: 390, height: 760 });
  await settle(page);
  const far = [mark("w1", "box", 300, 260, { label: "One" }), mark("w2", "box", 1200, 260, { label: "Two" }), mark("w3", "box", 2100, 260, { label: "Three" })];
  await drawn(app, draws(far));
  // 12 px words from 28 px ones: no smaller than 3 in 7, so no more than about 800 across.
  const [, , last] = far;
  if (last === undefined) throw new Error("no last box");
  await expect.poll(() => sees(app, last)).toBe(true);
  expect(view(app).width).toBeLessThan(820);
  await settle(page);

  // With the pen still, so is the view: it used to jump out to the whole board and back.
  const rested = view(app);
  const before = received(app, "view").length;
  await page.waitForTimeout(4500);
  expect(received(app, "view").length).toBe(before);

  // Going back and forth between far things moves the view and leaves the zoom alone.
  await drawn(app, draws([mark("w4", "box", 300, 460, { label: "Four" })]));
  await drawn(app, draws([mark("w5", "box", 2100, 460, { label: "Five" })]));
  await settle(page);
  expect(Math.abs(view(app).width - rested.width)).toBeLessThan(2);
});

onCall("the cursor comes to rest off the words, and its name fades", async (page, app) => {
  await drawn(app, draws([api]));
  const tag = page.locator(".agent-cursor span");
  await page.waitForTimeout(800);
  const box = await tag.boundingBox();
  // The box is 300..480 by 260..350 on screen.
  const clear = box !== null && (box.x >= 480 || box.y >= 350 || box.x + box.width <= 300 || box.y + box.height <= 260);
  expect(clear).toBe(true);
  await expect(tag).toHaveCSS("opacity", "0", { timeout: 5000 });
});
