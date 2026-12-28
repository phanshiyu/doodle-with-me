import { join } from "node:path";
import { expect, test } from "@playwright/test";

import { tone } from "../dev/fake-app.mjs";
import {
  BLUE,
  BOX,
  colourAt,
  inked,
  joinCall,
  loudestOver,
  open,
  received,
  say,
  SHOTS,
  waitFor,
  YELLOW,
} from "./support";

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

    // Nothing the agent drew came back as the person's, in any report so far.
    const echoed = () =>
      received(app, "shapes").flatMap((m) => [...m.changed.map((e) => e.id), ...m.removed]);
    expect(echoed().filter((id) => /^s\d+(-label)?$/.test(id))).toEqual([]);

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
    expect(await colourAt(page, 630, 270)).toBe("fffdf7");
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
    await expect.poll(() => colourAt(page, 305, 450)).toBe("fffdf7");
    await page.waitForTimeout(300);
    await page.screenshot({ path: join(SHOTS, "after-stop-light.png") });
    await page.evaluate(() => window.loudest());
    app.voice(3, tone(1000));
    say(app, 3, 1000, urgent);
    await page.waitForTimeout(1500);
    expect(await page.evaluate(() => window.loudest())).toBeLessThan(0.001);
    expect(await colourAt(page, 305, 450)).toBe("fffdf7");
    expect(received(app, "played")).toHaveLength(2);

    // A lost line is said so, and the page joins again by itself. The board is merged, not replaced.
    app.drop();
    await expect(page.getByText("Lost the line. Redialling…")).toBeVisible();
    await waitFor(app, "join", 2);
    app.send({ type: "board", shapes: [{ ...BOX, shape: "s4", x: 900, y: 260, label: "Old", colour: "blue" }] });
    await expect.poll(() => colourAt(page, 910, 270)).toBe(BLUE);
    expect(await colourAt(page, 310, 270)).toBe(YELLOW);

    // Through a duck, a stop and a reconnect too.
    expect(echoed().filter((id) => /^s\d+(-label)?$/.test(id))).toEqual([]);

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
    const empty = await colourAt(page, 630, 270);
    expect(await colourAt(page, 310, 270)).not.toBe(empty);
    say(app, 2, 4000, { ...BOX, shape: "s2", x: 620, y: 260, label: "Urgent jobs", colour: "yellow", start_ms: 0, end_ms: 2400 });
    await expect.poll(() => colourAt(page, 630, 270)).not.toBe(empty);
    await page.waitForTimeout(1200);
    await page.screenshot({ path: join(SHOTS, "mid-draw-dark.png") });
    app.send({ type: "stop", sentence: 2 });
    app.send({ type: "caption", who: "you", text: "No, no second queue." });
    await waitFor(app, "stopped");
    await page.waitForTimeout(500);
    await expect.poll(() => colourAt(page, 630, 270)).toBe(empty);
    expect(await colourAt(page, 310, 270)).not.toBe(empty);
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
