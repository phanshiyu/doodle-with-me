import { expect, test } from "@playwright/test";
import { joinCall, open } from "./support";

for (const before of ["nothing", "two fingers", "one finger"]) {
  for (let n = 0; n < 25; n++) {
    test(`tap after ${before} ${String(n)}`, async ({ browser }) => {
      const context = await browser.newContext({ viewport: { width: 390, height: 760 }, hasTouch: true, isMobile: true, permissions: ["microphone"] });
      const page = await context.newPage();
      const { app } = await open(page);
      try {
        await joinCall(page, app);
        const session = await context.newCDPSession(page);
        const touch = (type: "touchStart" | "touchMove" | "touchEnd", points: [number, number][]) =>
          session.send("Input.dispatchTouchEvent", { type, touchPoints: points.map(([x, y], id) => ({ x, y, id })) });
        await page.waitForTimeout(500);
        const fingers = (y: number): [number, number][] => (before === "two fingers" ? [[120, y], [240, y]] : [[120, y]]);
        if (before !== "nothing") {
          await touch("touchStart", fingers(300));
          for (let y = 300; y <= 420; y += 20) await touch("touchMove", fingers(y));
          await touch("touchEnd", []);
          await page.waitForTimeout(500);
        }
        await page.evaluate(() => {
          const seen: string[] = [];
          Object.assign(window, { seen });
          for (const type of ["touchstart", "touchend", "touchcancel", "pointerdown", "pointerup", "pointercancel", "click", "contextmenu", "change"])
            window.addEventListener(type, (event) => seen.push(`${type}:${(event.target as HTMLElement).tagName}.${(event.target as HTMLElement).className.toString().slice(0, 24)}@${String(Math.round(event.timeStamp))}`), { capture: true });
        });
        const draw = page.getByRole("radio", { name: "Draw" });
        await page.getByTitle(/Draw/).first().tap();
        const first = await expect(draw).toBeChecked({ timeout: 2000 }).then(() => true, () => false);
        if (!first) {
          const seen = await page.evaluate(() => (window as unknown as { seen: string[] }).seen.join(" "));
          await page.getByTitle(/Draw/).first().tap();
          const second = await expect(draw).toBeChecked({ timeout: 2000 }).then(() => true, () => false);
          console.log(`PROBE after ${before}: missed, second tap ${second ? "worked" : "missed too"}; ${seen}`);
        } else console.log(`PROBE after ${before}: ok`);
      } finally {
        await app.close();
        await context.close();
      }
    });
  }
}
