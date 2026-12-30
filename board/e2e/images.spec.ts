// A pasted image too large for the app is made smaller in the page, with the real editor.
import { expect, test, type Page } from "@playwright/test";

import { MOST_IMAGE } from "../src/protocol/messages";
import { joinCall, open, received, waitFor } from "./support";

/** Drops a picture of noise on the board, which PNG can't pack: far too large to send as it is. */
const dropNoise = (page: Page, width: number, height: number): Promise<void> =>
  page.evaluate(
    async ([w, h]) => {
      const canvas = document.createElement("canvas");
      canvas.width = w ?? 0;
      canvas.height = h ?? 0;
      const context = canvas.getContext("2d");
      if (context === null) throw new Error("no canvas");
      const pixels = context.createImageData(canvas.width, canvas.height);
      for (let i = 0; i < pixels.data.length; i += 1) pixels.data[i] = i % 4 === 3 ? 255 : Math.floor(Math.random() * 256);
      context.putImageData(pixels, 0, 0);
      const blob = await new Promise<Blob | null>((done) => {
        canvas.toBlob(done, "image/png");
      });
      if (blob === null) throw new Error("no picture");
      const files = new DataTransfer();
      files.items.add(new File([blob], "noise.png", { type: "image/png" }));
      document
        .querySelector("canvas.excalidraw__canvas.interactive")
        ?.dispatchEvent(new DragEvent("drop", { bubbles: true, cancelable: true, clientX: 500, clientY: 400, dataTransfer: files }));
    },
    [width, height],
  );

const natural = (page: Page, data: string): Promise<number[]> =>
  page.evaluate(async (src) => {
    const image = new Image();
    image.src = src;
    await image.decode();
    return [image.naturalWidth, image.naturalHeight];
  }, data);

test("a pasted image too large to send is made smaller, with its shape", async ({ page }) => {
  const { app, problems } = await open(page);
  try {
    await joinCall(page, app);
    await dropNoise(page, 1200, 800);
    await waitFor(app, "image");
    const data = received(app, "image")[0]?.data ?? "";
    expect(data.length).toBeLessThanOrEqual(MOST_IMAGE);
    const [width = 0, height = 1] = await natural(page, data);
    expect(width / height).toBeCloseTo(1.5, 1);
    expect(received(app, "image_lost")).toEqual([]);
    expect(problems).toEqual([]);
  } finally {
    await app.close();
  }
});

test("a pasted image that can't be made small enough is said aloud to both", async ({ page }) => {
  const { app, problems } = await open(page);
  try {
    await joinCall(page, app);
    // A browser whose every copy comes out too large.
    await page.evaluate((most) => {
      HTMLCanvasElement.prototype.toDataURL = () => `data:image/webp;base64,${"A".repeat(most)}`;
    }, MOST_IMAGE);
    await dropNoise(page, 1200, 800);
    await waitFor(app, "image_lost");
    await expect(page.getByText("That image is too large to keep.")).toBeVisible();
    expect(received(app, "image")).toEqual([]);
    expect(problems).toEqual([]);
  } finally {
    await app.close();
  }
});
