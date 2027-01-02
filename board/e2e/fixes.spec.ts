import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";

import type { FakeApp } from "../dev/fake-app.mjs";
import type { WireElement } from "../src/protocol/messages";
import { parseToApp } from "../src/protocol/parse";
import {
  BLUE,
  BOX,
  colourAt,
  inked,
  joinCall,
  open,
  received,
  say,
  SHOTS,
  waitFor,
  YELLOW,
} from "./support";

type Body = (page: Page, app: FakeApp, problems: string[]) => Promise<void>;

/** A page on a fake app, closed afterwards. `join` answers the panel first. */
const onCall = (name: string, body: Body, { joined = true } = {}): void => {
  test(name, async ({ page }) => {
    const { app, problems } = await open(page);
    try {
      if (joined) await joinCall(page, app);
      await body(page, app, problems);
      expect(problems).toEqual([]);
    } finally {
      await app.close();
    }
  });
};

/** Each element as the app last heard of it. */
const told = (app: FakeApp): Map<string, WireElement> =>
  new Map(received(app, "shapes").flatMap((m) => m.changed.map((e) => [e.id, e] as const)));
/** Each element as the page last said it really is, whoever it belongs to. */
const known = (app: FakeApp): Map<string, WireElement> =>
  new Map(
    app.messages.flatMap((raw) => {
      const message = parseToApp(raw);
      const changed = message?.type === "shapes" || message?.type === "drawn" ? message.changed : [];
      return changed.map((e) => [e.id, e] as const);
    }),
  );
const gone = (app: FakeApp): string[] => received(app, "shapes").flatMap((m) => m.removed);
const at = (element: WireElement | undefined, field: string): number => {
  const value = element?.[field];
  return typeof value === "number" ? value : Number.NaN;
};
/** The reports have had time to go out. */
const settle = (page: Page): Promise<void> => page.waitForTimeout(600);

const drag = async (page: Page, from: [number, number], to: [number, number]): Promise<void> => {
  await page.mouse.move(...from);
  await page.mouse.down();
  await page.mouse.move(...to, { steps: 12 });
  await page.mouse.up();
};

const tool = async (page: Page, key: string): Promise<void> => {
  await page.keyboard.press("Escape");
  await page.keyboard.press(key);
};

const box = (shape: string, x: number, y: number, colour = "yellow") => ({
  ...BOX,
  shape,
  x,
  y,
  label: "Queue",
  colour,
  start_ms: 0,
  end_ms: 600,
});
const still = (shape: string, x: number, y: number) => ({ ...BOX, shape, x, y, label: "Old", colour: "blue" });
const ellipse = (id: string, version: number, x: number, more: object = {}) => ({
  id,
  type: "ellipse",
  version,
  x,
  y: 420,
  width: 120,
  height: 90,
  strokeColor: "#1e1e1e",
  backgroundColor: "#b2f2bb",
  fillStyle: "solid",
  ...more,
});
const GREEN = "b2f2bb";

onCall("a moved box takes its label, and so does the person's own", async (page, app) => {
  say(app, 1, 700, box("s1", 300, 260));
  await waitFor(app, "played");
  await settle(page);
  expect(received(app, "shapes")).toEqual([]);

  await drag(page, [320, 280], [420, 380]);
  await expect.poll(() => told(app).has("s1-label")).toBe(true);
  expect(at(told(app).get("s1"), "x")).toBe(400);
  expect(at(told(app).get("s1-label"), "x")).toBeGreaterThan(400);

  // A rectangle of their own with words in it.
  await tool(page, "r");
  await drag(page, [700, 420], [900, 520]);
  await page.keyboard.press("Enter");
  await page.keyboard.type("mine");
  await page.keyboard.press("Escape");
  const label = () => [...told(app).values()].find((e) => e["text"] === "mine");
  await expect.poll(() => label()).toBeDefined();
  const before = at(label(), "x");
  const shape = String(label()?.["containerId"]);
  await tool(page, "v");
  await drag(page, [700, 470], [640, 470]);
  await expect.poll(() => at(label(), "x")).toBeCloseTo(before - 60, 0);
  expect(told(app).has(shape)).toBe(true);
});

onCall("a box the person is pressing on is not moved from under their hand", async (page, app) => {
  say(app, 1, 700, box("s1", 300, 260));
  await waitFor(app, "played");
  await settle(page);
  await tool(page, "v");
  await page.mouse.move(320, 280);
  await page.mouse.down();
  const moved = still("s1", 600, 260);
  app.send({ type: "say", sentence: 2, text: "", rate: 24_000, words: [], length_ms: 0, strokes: [{ act: "move", shape: "m1", mark: moved, also: [], start_ms: 0, end_ms: 300 }] });
  app.send({ type: "say_done", sentence: 2 });
  await waitFor(app, "played", 2);
  await page.mouse.up();
  // It is theirs now, and where they left it.
  await expect.poll(() => told(app).has("s1")).toBe(true);
  expect(at(told(app).get("s1"), "x")).toBe(300);
  await expect.poll(() => colourAt(page, 310, 270)).toBe(YELLOW);
});

onCall("a half-drawn box the person moved survives a stop, label and all", async (page, app) => {
  say(app, 1, 6000, { ...box("s1", 300, 260), label: "A rather long label", end_ms: 5000 });
  await page.waitForTimeout(4200);
  await drag(page, [320, 280], [420, 420]);
  app.send({ type: "stop", sentence: 1 });
  await waitFor(app, "stopped");
  await settle(page);
  expect(told(app).has("s1")).toBe(true);
  expect(told(app).has("s1-label")).toBe(true);
  expect(gone(app)).toEqual([]);
  await expect.poll(() => colourAt(page, 410, 410)).toBe(YELLOW);
});

onCall("an arrow tied to a box being drawn stays tied", async (page, app) => {
  say(app, 1, 4000, { ...box("s1", 300, 260), end_ms: 3500 });
  await page.waitForTimeout(2000);
  await tool(page, "a");
  // From open canvas: the tool's panel covers the left side.
  await drag(page, [600, 500], [480, 340]);
  await waitFor(app, "played");
  await expect.poll(() => known(app).get("s1")?.["width"]).toBe(190);
  const arrow = [...told(app).values()].find((e) => e.type === "arrow");
  expect(arrow?.["endBinding"]).toMatchObject({ elementId: "s1" });
  await expect.poll(() => known(app).get("s1")?.["boundElements"]).toContainEqual({ id: arrow?.id, type: "arrow" });
  // The box was finished, and labelled, despite the arrow.
  expect(known(app).get("s1-label")?.["text"]).toBe("Queue");
  // Tying an arrow to it did not make it the person's.
  expect(told(app).has("s1")).toBe(false);
});

onCall("a stop takes the box and leaves the person's arrow, untied", async (page, app) => {
  say(app, 1, 8000, { ...box("s1", 300, 260), end_ms: 7000 });
  await page.waitForTimeout(3000);
  await tool(page, "a");
  // From open canvas: the tool's panel covers the left side.
  await drag(page, [600, 500], [480, 340]);
  const arrow = () => [...told(app).values()].find((e) => e.type === "arrow");
  await expect.poll(() => arrow()?.["endBinding"]).toMatchObject({ elementId: "s1" });
  app.send({ type: "stop", sentence: 1 });
  await expect.poll(() => arrow()?.["endBinding"]).toBeNull();
  await expect.poll(() => colourAt(page, 420, 340)).toBe("fffdf7");
  await settle(page);
  expect(gone(app)).toEqual([]);
  // The arrow is still drawn.
  await expect.poll(() => inked(page, 560, 447)).toBeGreaterThan(0);
});

onCall("the newer version of a shape wins, whichever side has it", async (page, app) => {
  app.send({ type: "board", shapes: [ellipse("e", 5, 600)] });
  await expect.poll(() => colourAt(page, 660, 465)).toBe(GREEN);
  await settle(page);
  expect(received(app, "shapes")).toEqual([]);

  // The app's is newer: the page takes it, and has nothing to say.
  app.send({ type: "board", shapes: [ellipse("e", 9, 800)] });
  await expect.poll(() => colourAt(page, 860, 465)).toBe(GREEN);
  expect(await colourAt(page, 660, 465)).toBe("fffdf7");
  await settle(page);
  expect(received(app, "shapes")).toEqual([]);

  // The app's is older: the page keeps its own and reports it.
  app.send({ type: "board", shapes: [ellipse("e", 2, 200)] });
  await expect.poll(() => at(told(app).get("e"), "x")).toBe(800);
  expect(await colourAt(page, 860, 465)).toBe(GREEN);
  expect(await colourAt(page, 260, 465)).toBe("fffdf7");
});

onCall("what went into a dying line is sent again", async (page, app) => {
  say(app, 1, 700, box("s1", 300, 260));
  await waitFor(app, "played");
  app.send({ type: "board", shapes: [ellipse("e", 2, 600)] });
  await expect.poll(() => colourAt(page, 660, 465)).toBe(GREEN);
  await settle(page);

  app.deafen(true);
  await drag(page, [320, 280], [320, 180]);
  await drag(page, [660, 465], [760, 465]);
  await tool(page, "r");
  await drag(page, [900, 250], [1000, 330]);
  await settle(page);
  app.drop();
  app.deafen(false);
  await waitFor(app, "join", 2);
  // The app has none of it.
  app.send({ type: "board", shapes: [still("s1", 300, 260), ellipse("e", 2, 600)] });
  await expect.poll(() => at(told(app).get("s1"), "y")).toBe(160);
  await expect.poll(() => at(told(app).get("e"), "x")).toBe(700);
  expect(told(app).has("s1-label")).toBe(true);
  expect([...told(app).values()].some((e) => e.type === "rectangle" && e.id !== "s1")).toBe(true);
});

onCall("a box cut by a lost line comes back with the app's board", async (page, app) => {
  say(app, 1, 6000, { ...box("s1", 300, 260), end_ms: 5000 });
  await expect.poll(() => colourAt(page, 320, 265)).toBe(YELLOW);
  app.drop();
  await expect.poll(() => colourAt(page, 320, 265)).toBe("fffdf7");
  await waitFor(app, "join", 2);
  app.send({ type: "board", shapes: [still("s1", 300, 260)] });
  await expect.poll(() => colourAt(page, 310, 270)).toBe(BLUE);
});

onCall("shapes from the app are checked one by one", async (page, app, problems) => {
  app.send({
    type: "board",
    shapes: [
      { ...ellipse("frame", 1, 100), type: "iframe", customData: { generationData: { status: "done", html: "secret" } } },
      { id: "no-points", type: "arrow", version: 1, x: 0, y: 0, width: 5, height: 5 },
      { nonsense: true },
      ellipse("e", 1, 600, { link: "javascript:alert(1)", customData: { secret: "secret" } }),
    ],
  });
  await expect.poll(() => colourAt(page, 660, 465)).toBe(GREEN);
  await expect.poll(() => problems).toEqual(["Left out 3 shapes the page can't read."]);
  problems.length = 0;
  await drag(page, [660, 465], [700, 465]);
  await expect.poll(() => told(app).has("e")).toBe(true);
  expect(told(app).get("e")?.["link"]).toBeNull();
  expect(told(app).get("e")).not.toHaveProperty("customData");
});

onCall("opening another file reports what left the board", async (page, app) => {
  say(app, 1, 700, box("s1", 300, 260));
  await waitFor(app, "played");
  app.send({ type: "board", shapes: [still("s1", 300, 260), ellipse("e", 1, 600)] });
  await expect.poll(() => colourAt(page, 660, 465)).toBe(GREEN);
  await page.evaluate((other) => {
    const data = new DataTransfer();
    const file = { type: "excalidraw", version: 2, elements: [other], appState: {}, files: {} };
    data.items.add(new File([JSON.stringify(file)], "other.excalidraw", { type: "application/json" }));
    const target = document.querySelector(".excalidraw-container");
    target?.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, dataTransfer: data }));
  }, ellipse("from-file", 1, 900));
  await expect.poll(() => gone(app).sort()).toEqual(["e", "s1", "s1-label"]);
});

onCall("a finished box off screen waits for the mouse to be let go", async (page, app) => {
  say(app, 1, 700, box("s1", 300, 260));
  await waitFor(app, "played");
  await tool(page, "p");
  await page.mouse.move(900, 600);
  await page.mouse.down();
  say(app, 2, 700, box("far", 3000, 260));
  await waitFor(app, "played", 2);
  await page.waitForTimeout(700);
  expect(await colourAt(page, 310, 270)).toBe(YELLOW);
  await page.mouse.up();
  say(app, 3, 700, box("farther", 6000, 260));
  await waitFor(app, "played", 3);
  await expect.poll(() => colourAt(page, 310, 270)).not.toBe(YELLOW);
});

onCall("after Join the board has the keys, and Mute says what it will do", async (page, app) => {
  await page.keyboard.press("r");
  await expect(page.getByRole("radio", { name: "Rectangle" })).toBeChecked();
  await page.getByRole("button", { name: "Mute" }).click();
  const unmute = page.getByRole("button", { name: "Unmute" });
  await expect(unmute).toBeVisible();
  await expect(unmute).not.toHaveAttribute("aria-pressed");
  await waitFor(app, "mute");
});

onCall("a lost microphone is said so, and can be reconnected", async (page, app) => {
  const lost = page.getByRole("alert").filter({ hasText: "wandered off" });
  await page.evaluate(() => {
    for (const track of window.streams.at(-1)?.getTracks() ?? []) {
      track.stop();
      track.dispatchEvent(new Event("ended"));
    }
  });
  await expect(lost).toBeVisible();
  await page.screenshot({ path: join(SHOTS, "unplugged-light.png") });
  await page.getByRole("button", { name: "Reconnect" }).click();
  await expect(lost).toHaveCount(0);
  let from = app.sounds.length;
  await expect.poll(() => app.sounds.length).toBeGreaterThan(from + 10);

  // The system takes the sound away from the microphone's context.
  await page.evaluate(() => window.contexts.at(-1)?.suspend());
  await expect(lost).toBeVisible();
  await page.getByRole("button", { name: "Reconnect" }).click();
  await expect(lost).toHaveCount(0);
  from = app.sounds.length;
  await expect.poll(() => app.sounds.length).toBeGreaterThan(from + 10);
});

onCall("a suspended voice is resumed, and hanging up gives the sound card back", async (page, app) => {
  say(app, 1, 3000, box("s1", 300, 260));
  await page.waitForTimeout(500);
  // The first context the page made is the voice's or the microphone's: suspend the voice's.
  const states = () => page.evaluate(() => window.contexts.map((c) => c.state));
  await page.evaluate(() => window.contexts[0]?.suspend());
  await waitFor(app, "played");
  await page.getByRole("button", { name: "Hang up" }).click();
  await expect.poll(async () => new Set(await states())).toEqual(new Set(["closed"]));
});

onCall(
  "Just look takes back a Join that is still waiting for permission",
  async (page, app) => {
    await page.evaluate(() => {
      const ask = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
      Object.defineProperty(navigator.mediaDevices, "getUserMedia", {
        configurable: true,
        value: (constraints: MediaStreamConstraints) =>
          new Promise<MediaStream>((resolve) => {
            document.addEventListener("allow", () => void ask(constraints).then(resolve), { once: true });
          }),
      });
    });
    await page.getByRole("button", { name: "Join" }).click();
    await page.keyboard.press("Escape");
    await expect(page.getByText("Just looking.")).toBeVisible();
    await page.evaluate(() => document.dispatchEvent(new Event("allow")));
    await settle(page);
    expect(received(app, "join")).toEqual([]);
    expect(app.sounds).toEqual([]);
    expect(await page.evaluate(() => window.streams.flatMap((s) => s.getTracks().map((t) => t.readyState)))).toEqual(["ended"]);
  },
  { joined: false },
);

for (const [name, says] of [
  ["NotAllowedError", "No microphone, no call."],
  ["NotFoundError", "isn't offering a microphone"],
  ["NotReadableError", "didn't start"],
] as const) {
  onCall(
    `${name} is explained in the panel and in the bar`,
    async (page) => {
      await page.evaluate((error) => {
        Object.defineProperty(navigator.mediaDevices, "getUserMedia", {
          configurable: true,
          value: () => Promise.reject(new DOMException("no", error)),
        });
      }, name);
      await page.getByRole("button", { name: "Join" }).click();
      await expect(page.getByRole("alert")).toContainText(says);
      await page.getByRole("button", { name: "Just look" }).click();
      await page.getByRole("button", { name: "Join" }).click();
      await expect(page.getByRole("group", { name: "Call" }).getByRole("alert")).toContainText(says);
    },
    { joined: false },
  );
}

/** How far apart two CSS colours are, as WCAG counts contrast. */
const contrast = (page: Page): Promise<number> =>
  page.evaluate(() => {
    const light = (css: string): number => {
      const [r = 0, g = 0, b = 0] = (css.match(/\d+/g) ?? []).map((v) => {
        const c = Number(v) / 255;
        return c <= 0.04 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
      });
      return 0.2126 * r + 0.7152 * g + 0.0722 * b;
    };
    const tag = document.querySelector(".agent-cursor span");
    const cursor = light(tag === null ? "" : getComputedStyle(tag).backgroundColor);
    const paper = light(document.documentElement.dataset["theme"] === "dark" ? "rgb(18,18,18)" : "rgb(255,255,255)");
    return (Math.max(cursor, paper) + 0.05) / (Math.min(cursor, paper) + 0.05);
  });

onCall("the agent's cursor stands out in both themes", async (page, app) => {
  say(app, 1, 700, box("s1", 300, 260));
  await waitFor(app, "played");
  await expect(page.locator(".agent-cursor")).toBeVisible();
  expect(await contrast(page)).toBeGreaterThan(4);
  await page.screenshot({ path: join(SHOTS, "cursor-light.png") });
  await page.keyboard.press("Alt+Shift+D");
  await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
  expect(await contrast(page)).toBeGreaterThan(4);
  await page.screenshot({ path: join(SHOTS, "cursor-dark.png") });
});

onCall("on a phone, Hang up stays on screen whatever the bar says", async (page, app, problems) => {
  await page.setViewportSize({ width: 390, height: 760 });
  await page.keyboard.press("Alt+Shift+D");
  const fits = async (): Promise<void> => {
    const hang = await page.getByRole("button", { name: "Hang up" }).boundingBox();
    expect(hang?.x).toBeGreaterThanOrEqual(0);
    expect((hang?.x ?? 0) + (hang?.width ?? 0)).toBeLessThanOrEqual(390);
  };
  const statuses = [
    [{ state: "getting_ready", waiting_for: "microphone" }, "Getting ready…"],
    [{ state: "working", what: "running" }, "Claude is running a command"],
    [{ state: "cant_hear", why: "silent" }, "I can't hear any words"],
  ] as const;
  for (const [status, words] of statuses) {
    app.send({ type: "status", status, times: 1 });
    await expect(page.getByText(words)).toBeVisible();
    await fits();
  }
  await page.evaluate(() => {
    for (const track of window.streams.at(-1)?.getTracks() ?? []) track.dispatchEvent(new Event("ended"));
  });
  await fits();
  await app.close();
  await expect(page.getByText("Lost the line. Redialling…")).toBeVisible();
  await fits();
  await page.screenshot({ path: join(SHOTS, "narrow-line-lost-dark.png") });
  // Redialling a closed door is noisy, as it should be.
  problems.length = 0;
});

onCall("a tab that lost the call to another tab stops, and doesn't redial", async (page, app) => {
  await waitFor(app, "join");
  app.hangUp(4001);
  await expect(page.getByText("The call moved to another tab.")).toBeVisible();
  // The first redial would come after half a second.
  await page.waitForTimeout(1500);
  expect(received(app, "join")).toHaveLength(1);
  const live = await page.evaluate(() =>
    window.streams.some((stream) => stream.getTracks().some((track) => track.readyState === "live")),
  );
  expect(live).toBe(false);
});

onCall("a struck line that wraps is struck on both its lines", async (page, app) => {
  const rows = ["~• Orders are kept for seven years\n  and then moved", "~• Queue"];
  say(app, 1, 700, { ...box("s1", 300, 260), width: 360, height: 126, titled: true, rows });
  await waitFor(app, "drawn");
  await settle(page);
  await expect.poll(() => known(app).has("s1~strike1")).toBe(true);
  const top = (id: string): number => at(known(app).get(`s1~${id}`), "y");
  const line = at(known(app).get("s1~rows"), "height") / 3;
  expect(top("strike0-1") - top("strike0")).toBeCloseTo(line, 0);
  expect(top("strike1") - top("strike0")).toBeCloseTo(2 * line, 0);
});
