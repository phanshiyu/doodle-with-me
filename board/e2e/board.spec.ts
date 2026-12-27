import { mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";

import { startFakeApp, tone, type FakeApp } from "../dev/fake-app.mjs";
import { parseToApp } from "../src/protocol/parse";
import type { ToApp } from "../src/protocol/messages";

const SHOTS = join(tmpdir(), "doodle-board-shots");
mkdirSync(SHOTS, { recursive: true });

declare global {
  interface Window {
    loudest: () => number;
    listening: () => void;
    violations: string[];
  }
}

/** Listens to what the page plays and keeps the loudest sample since the last look. */
const tap = (): void => {
  window.violations = [];
  document.addEventListener("securitypolicyviolation", (event) => {
    window.violations.push(`${event.violatedDirective} ${event.blockedURI}`);
  });
  let peak = 0;
  window.loudest = () => {
    const heard = peak;
    peak = 0;
    return heard;
  };
  window.listening = () => undefined;
  const original = Object.getOwnPropertyDescriptor(HTMLMediaElement.prototype, "srcObject");
  Object.defineProperty(HTMLMediaElement.prototype, "srcObject", {
    set(this: HTMLMediaElement, stream: MediaStream) {
      original?.set?.call(this, stream);
      const context = new AudioContext();
      const analyser = context.createAnalyser();
      context.createMediaStreamSource(stream).connect(analyser);
      const samples = new Float32Array(analyser.fftSize);
      setInterval(() => {
        analyser.getFloatTimeDomainData(samples);
        peak = samples.reduce((max, sample) => Math.max(max, Math.abs(sample)), peak);
      }, 10);
      window.listening = () => {
        void context.resume();
      };
    },
  });
};

interface Opened {
  app: FakeApp;
  problems: string[];
}

async function open(page: Page): Promise<Opened> {
  const app = await startFakeApp();
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => {
    // The tests' own reading of pixels sets this one off.
    if (message.text().startsWith("Canvas2D: Multiple readback operations")) return;
    if (message.type() === "error" || message.type() === "warning") problems.push(message.text());
  });
  page.on("request", (request) => {
    const url = request.url();
    if (!url.startsWith(app.url) && !url.startsWith("data:") && !url.startsWith("blob:")) {
      problems.push(`left the machine: ${url}`);
    }
  });
  await page.addInitScript(tap);
  await page.goto(app.url);
  return { app, problems };
}

const isType = <T extends ToApp["type"]>(message: ToApp, type: T): message is Extract<ToApp, { type: T }> =>
  message.type === type;

const received = <T extends ToApp["type"]>(app: FakeApp, type: T) =>
  app.messages.flatMap((raw) => {
    const message = parseToApp(raw);
    if (message === undefined) throw new Error(`The page sent nonsense: ${JSON.stringify(raw)}`);
    return isType(message, type) ? [message] : [];
  });

const waitFor = async (app: FakeApp, type: ToApp["type"], count = 1): Promise<void> => {
  await expect.poll(() => received(app, type).length, { timeout: 15_000 }).toBeGreaterThanOrEqual(count);
};

/** The colour of the drawn board at a point, as rrggbb. */
const colourAt = (page: Page, x: number, y: number): Promise<string> =>
  page.evaluate(
    ([px, py]) => {
      const canvas = document.querySelector<HTMLCanvasElement>("canvas.excalidraw__canvas.static");
      const scale = window.devicePixelRatio;
      const data = canvas?.getContext("2d")?.getImageData((px ?? 0) * scale, (py ?? 0) * scale, 1, 1).data;
      return [...(data ?? [])]
        .slice(0, 3)
        .map((v) => v.toString(16).padStart(2, "0"))
        .join("");
    },
    [x, y],
  );

/** How many pixels around a point have something drawn on them. */
const inked = (page: Page, x: number, y: number): Promise<number> =>
  page.evaluate(
    ([px, py]) => {
      const canvas = document.querySelector<HTMLCanvasElement>("canvas.excalidraw__canvas.static");
      const data = canvas?.getContext("2d")?.getImageData((px ?? 0) - 6, py ?? 0, 12, 1).data ?? [];
      let dark = 0;
      for (let i = 0; i < data.length; i += 4) if ((data[i] ?? 255) < 200) dark++;
      return dark;
    },
    [x, y],
  );

const loudestOver = async (page: Page, ms: number): Promise<number> => {
  await page.evaluate(() => window.loudest());
  await page.waitForTimeout(ms);
  return page.evaluate(() => window.loudest());
};

const BOX = { kind: "box", width: 190, height: 92 };
const YELLOW = "ffec99";
const BLUE = "a5d8ff";

const say = (app: FakeApp, sentence: number, ms: number, stroke: object, rate = 24_000): void => {
  app.send({ type: "say", sentence, rate, words: [], length_ms: ms, strokes: [stroke] });
  app.voice(sentence, tone(ms, rate));
  app.send({ type: "say_done", sentence });
};

const joinCall = async (page: Page, app: FakeApp): Promise<void> => {
  await page.getByRole("button", { name: "Join" }).click();
  await waitFor(app, "join");
  await page.evaluate(() => {
    window.listening();
  });
  app.send({ type: "call", state: "open" });
};

test("a call: draw, duck, resume, stop, late sound, and the person's own box", async ({ page }) => {
  const { app, problems } = await open(page);
  try {
    await expect(page.getByRole("dialog", { name: "Your agent is on the line" })).toBeVisible();
    await expect(page.getByRole("button", { name: "Join" })).toBeFocused();
    await page.screenshot({ path: join(SHOTS, "join-light.png") });
    await joinCall(page, app);

    // Microphone frames: one kind byte and 320 samples, fifty a second.
    await expect.poll(() => app.sounds.length).toBeGreaterThan(10);
    const from = app.sounds.length;
    await page.waitForTimeout(2000);
    const heard = app.sounds.slice(from);
    expect(new Set(heard.map((s) => `${String(s.kind)}:${String(s.bytes)}`))).toEqual(new Set(["1:641"]));
    expect(heard.length).toBeGreaterThan(90);
    expect(heard.length).toBeLessThan(110);

    // A box is drawn while the sentence plays, and the person draws their own at the same time.
    app.send({ type: "caption", who: "agent", text: "A queue goes <b>between</b> the two." });
    say(app, 1, 2400, { ...BOX, shape: "s1", x: 300, y: 260, label: "Queue", colour: "yellow", start_ms: 200, end_ms: 2200 });
    await page.waitForTimeout(1300);
    await page.screenshot({ path: join(SHOTS, "mid-draw-light.png") });
    await expect(page.getByRole("log")).toContainText("<b>between</b>");
    expect(await page.evaluate(() => window.loudest())).toBeGreaterThan(0.1);

    await page.mouse.click(900, 600);
    await page.keyboard.press("r");
    await page.mouse.move(620, 420);
    await page.mouse.down();
    await page.mouse.move(820, 520, { steps: 25 });
    await page.mouse.up();

    await waitFor(app, "played");
    expect(received(app, "progress").at(-1)?.finished).toEqual(["s1"]);
    await expect.poll(() => colourAt(page, 310, 270)).toBe(YELLOW);
    await waitFor(app, "shapes");
    const mine = received(app, "shapes").flatMap((m) => m.changed);
    expect(new Set(mine.map((e) => e.type))).toEqual(new Set(["rectangle"]));
    expect(mine.map((e) => e.id)).not.toContain("s1");
    // Both are there.
    await expect.poll(() => inked(page, 620, 470)).toBeGreaterThan(0);

    // Undo takes back the person's box and leaves the agent's.
    await page.keyboard.press("ControlOrMeta+z");
    await expect.poll(() => inked(page, 620, 470)).toBe(0);
    expect(await colourAt(page, 310, 270)).toBe(YELLOW);
    await page.keyboard.press("ControlOrMeta+Shift+z");
    await expect.poll(() => inked(page, 620, 470)).toBeGreaterThan(0);

    // Duck drops the voice to a fifth and holds the pen.
    say(app, 2, 3000, { ...BOX, shape: "s2", x: 620, y: 260, label: "Worker", colour: "blue", start_ms: 800, end_ms: 2000 }, 22_050);
    await page.waitForTimeout(400);
    const full = await loudestOver(page, 200);
    app.send({ type: "duck", sentence: 2 });
    await page.waitForTimeout(300);
    const low = await loudestOver(page, 800);
    expect(low / full).toBeGreaterThan(0.1);
    expect(low / full).toBeLessThan(0.3);
    expect(await colourAt(page, 630, 270)).toBe("ffffff");
    app.send({ type: "resume", sentence: 2 });
    await waitFor(app, "played", 2);
    await expect.poll(() => colourAt(page, 630, 270)).toBe(BLUE);

    // Stop half way: the box goes, the voice stops, and late arrivals stay silent.
    const urgent = { ...BOX, shape: "s3", x: 300, y: 440, label: "Urgent", colour: "yellow", start_ms: 100, end_ms: 2600 };
    say(app, 3, 3000, urgent);
    await expect.poll(() => colourAt(page, 305, 450)).toBe(YELLOW);
    app.send({ type: "stop", sentence: 3 });
    await waitFor(app, "stopped");
    const [stopped] = received(app, "stopped");
    expect(stopped?.finished).toEqual([]);
    expect(stopped?.played_ms).toBeGreaterThan(100);
    expect(stopped?.played_ms).toBeLessThan(2600);
    await expect.poll(() => colourAt(page, 305, 450)).toBe("ffffff");
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(SHOTS, "after-stop-light.png") });
    await page.evaluate(() => window.loudest());
    app.voice(3, tone(1000));
    say(app, 3, 1000, urgent);
    await page.waitForTimeout(1500);
    expect(await page.evaluate(() => window.loudest())).toBeLessThan(0.001);
    expect(await colourAt(page, 305, 450)).toBe("ffffff");
    expect(received(app, "played")).toHaveLength(2);

    // A lost line is said so, and the page joins again by itself. The board is merged, not replaced.
    app.drop();
    await expect(page.getByText("Lost the line. Redialling…")).toBeVisible();
    await waitFor(app, "join", 2);
    app.send({ type: "board", shapes: [{ ...BOX, shape: "s4", x: 900, y: 260, label: "Old", colour: "blue" }] });
    await expect.poll(() => colourAt(page, 910, 270)).toBe(BLUE);
    expect(await colourAt(page, 310, 270)).toBe(YELLOW);

    await page.getByRole("button", { name: "Mute" }).press("Enter");
    await waitFor(app, "mute");
    await page.getByRole("button", { name: "Hang up" }).click();
    await waitFor(app, "hang_up");
    await expect(page.getByText("That's a wrap.", { exact: false })).toBeVisible();

    expect(await page.evaluate(() => window.violations)).toEqual([]);
    expect(problems).toEqual([]);
  } finally {
    await app.close();
  }
});

test("dark, Esc and a refused microphone", async ({ browser }) => {
  const context = await browser.newContext({ colorScheme: "dark", viewport: { width: 1280, height: 800 } });
  const page = await context.newPage();
  const { app, problems } = await open(page);
  try {
    await expect(page.locator("html")).toHaveAttribute("data-theme", "dark");
    await page.screenshot({ path: join(SHOTS, "join-dark.png") });
    // This context has no microphone permission.
    await page.evaluate(() => {
      const refuse = (): Promise<MediaStream> => Promise.reject(new DOMException("no", "NotAllowedError"));
      Object.defineProperty(navigator.mediaDevices, "getUserMedia", { value: refuse, configurable: true });
    });
    await page.getByRole("button", { name: "Join" }).click();
    await expect(page.getByRole("alert")).toContainText("No microphone, no call.");
    await page.screenshot({ path: join(SHOTS, "refused-dark.png") });
    await page.keyboard.press("Escape");
    await expect(page.getByRole("dialog")).toHaveCount(0);
    await expect(page.getByText("Just looking.")).toBeVisible();
    expect(problems).toEqual([]);
  } finally {
    await app.close();
    await context.close();
  }
});

test("dark, mid-draw and after a stop", async ({ browser }) => {
  const context = await browser.newContext({
    colorScheme: "dark",
    viewport: { width: 1280, height: 800 },
    permissions: ["microphone"],
  });
  const page = await context.newPage();
  const { app, problems } = await open(page);
  try {
    await joinCall(page, app);
    app.send({ type: "caption", who: "agent", text: "The API hands each job to a queue." });
    say(app, 1, 800, { ...BOX, shape: "s1", x: 300, y: 260, label: "API", colour: "blue", start_ms: 0, end_ms: 700 });
    await waitFor(app, "played");
    say(app, 2, 4000, { ...BOX, shape: "s2", x: 620, y: 260, label: "Urgent jobs", colour: "yellow", start_ms: 0, end_ms: 2400 });
    await page.waitForTimeout(1500);
    await page.screenshot({ path: join(SHOTS, "mid-draw-dark.png") });
    app.send({ type: "stop", sentence: 2 });
    app.send({ type: "caption", who: "you", text: "No, no second queue." });
    await waitFor(app, "stopped");
    await page.waitForTimeout(500);
    await page.screenshot({ path: join(SHOTS, "after-stop-dark.png") });
    await page.setViewportSize({ width: 390, height: 760 });
    await page.waitForTimeout(500);
    await page.screenshot({ path: join(SHOTS, "narrow-dark.png") });
    expect(problems).toEqual([]);
  } finally {
    await app.close();
    await context.close();
  }
});
