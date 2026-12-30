// The app leaves out Xiaolai, Excalidraw's Chinese handwriting font, which was more than half of
// it. Chinese shows in a system font, on the board and in a saved image.
import { expect, test } from "@playwright/test";

import { inked, joinCall, open, received, waitFor } from "./support";

const WORDS = "缓存 cache 队列";
/** What the browser's console says about a font file that isn't there. Nobody using it sees this. */
const EXPECTED = [/status of 404/, /^Failed to load font .*Xiaolai/s, /^Failed to fetch font family "Xiaolai"/];

test("Chinese typed on the board shows and saves, with nothing from outside", async ({ page }) => {
  // A save dialog that keeps what is written, in place of the browser's own.
  await page.addInitScript(() => {
    const saved: BlobPart[] = [];
    const write = (part: BlobPart): Promise<void> => Promise.resolve(void saved.push(part));
    const writable = { write, close: (): Promise<void> => Promise.resolve() };
    Object.assign(window, { saved, showSaveFilePicker: () => Promise.resolve({ createWritable: () => Promise.resolve(writable) }) });
  });
  const { app, problems } = await open(page);
  const missing: string[] = [];
  page.on("response", (response) => {
    if (response.status() >= 400) missing.push(new URL(response.url()).pathname);
  });
  try {
    await joinCall(page, app);
    await page.mouse.dblclick(400, 300);
    await page.keyboard.insertText(WORDS);
    await page.keyboard.press("Escape");
    await expect.poll(() => received(app, "shapes").flatMap((m) => m.changed.map((e) => e["text"]))).toContain(WORDS);
    // Somewhere down the middle of the first word there is ink.
    const across = async (): Promise<number> => {
      let dark = 0;
      for (let y = 302; y <= 322; y += 2) dark += await inked(page, 410, y);
      return dark;
    };
    await expect.poll(across).toBeGreaterThan(0);
    // The picture for the agent is drawn too.
    app.send({ type: "look", id: 1 });
    await waitFor(app, "picture");
    expect(received(app, "picture")[0]?.pngs.length).toBe(1);
    expect(await page.evaluate(() => window.violations)).toEqual([]);
    const before = problems.length;
    // And the person saves it, with no box telling them something went wrong.
    await page.keyboard.press("ControlOrMeta+Shift+E");
    await page.getByRole("button", { name: /SVG/ }).click();
    const file = (): Promise<string> =>
      page.evaluate(() => {
        const saved: unknown = Reflect.get(window, "saved");
        return Array.isArray(saved) ? new Blob(saved).text() : "";
      });
    await expect.poll(file).toContain("队列");
    await expect(page.getByText("Error", { exact: true })).toHaveCount(0);
    expect(missing.filter((path) => !path.startsWith("/fonts/Xiaolai/"))).toEqual([]);
    // Saving also logs that Excalidraw couldn't trim the fonts, which it does with any words.
    const odd = (line: string): boolean => !EXPECTED.some((expected) => expected.test(line));
    expect(problems.slice(0, before).filter(odd)).toEqual([]);
    expect(problems.filter((line) => line.startsWith("left the machine"))).toEqual([]);
  } finally {
    await app.close();
  }
});
