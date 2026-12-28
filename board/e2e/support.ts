import { mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, type Page } from "@playwright/test";

import { startFakeApp, tone, type FakeApp } from "../dev/fake-app.mjs";
import { parseToApp } from "../src/protocol/parse";
import type { ToApp } from "../src/protocol/messages";

export const SHOTS = join(tmpdir(), "doodle-board-shots");
mkdirSync(SHOTS, { recursive: true });

declare global {
  interface Window {
    loudest: () => number;
    listening: () => void;
    violations: string[];
    /** Every AudioContext the page made, and every microphone stream it got. */
    contexts: AudioContext[];
    streams: MediaStream[];
  }
}

/** Listens to what the page plays and keeps the loudest sample since the last look. */
const tap = (): void => {
  window.violations = [];
  window.contexts = [];
  window.streams = [];
  const Real = AudioContext;
  window.AudioContext = class extends Real {
    constructor() {
      super();
      window.contexts.push(this);
    }
  };
  const ask = navigator.mediaDevices.getUserMedia.bind(navigator.mediaDevices);
  Object.defineProperty(navigator.mediaDevices, "getUserMedia", {
    configurable: true,
    value: async (constraints: MediaStreamConstraints) => {
      const stream = await ask(constraints);
      window.streams.push(stream);
      return stream;
    },
  });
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
    set(this: HTMLMediaElement, stream: MediaStream | null) {
      original?.set?.call(this, stream);
      // Hanging up lets go of the stream.
      if (stream === null) return;
      const context = new Real();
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

export interface Opened {
  app: FakeApp;
  problems: string[];
}

export async function open(page: Page): Promise<Opened> {
  const app = await startFakeApp();
  const problems: string[] = [];
  page.on("pageerror", (error) => problems.push(error.message));
  page.on("console", (message) => {
    // The tests' own reading of pixels sets this one off.
    if (message.text().startsWith("Canvas2D: Multiple readback operations")) return;
    // Excalidraw listens for `unload`, which newer Chromes don't allow any more. It loses nothing by it.
    if (message.text().startsWith("Permissions policy violation: unload")) return;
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

export const received = <T extends ToApp["type"]>(app: FakeApp, type: T) =>
  app.messages.flatMap((raw) => {
    const message = parseToApp(raw);
    if (message === undefined) throw new Error(`The page sent nonsense: ${JSON.stringify(raw)}`);
    return isType(message, type) ? [message] : [];
  });

export const waitFor = async (app: FakeApp, type: ToApp["type"], count = 1): Promise<void> => {
  await expect.poll(() => received(app, type).length, { timeout: 15_000 }).toBeGreaterThanOrEqual(count);
};

/** The colour of the drawn board at a point, as rrggbb. */
export const colourAt = (page: Page, x: number, y: number): Promise<string> =>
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
export const inked = (page: Page, x: number, y: number): Promise<number> =>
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

export const loudestOver = async (page: Page, ms: number): Promise<number> => {
  await page.evaluate(() => window.loudest());
  await page.waitForTimeout(ms);
  return page.evaluate(() => window.loudest());
};

export const BOX = { kind: "box", width: 190, height: 92 };
export const YELLOW = "ffec99";
export const BLUE = "a5d8ff";

/** A mark with its times, as these tests write one. */
export interface Timed {
  start_ms: number;
  end_ms: number;
}

export const drawing = <T extends Timed>({ start_ms, end_ms, ...mark }: T) => ({ act: "draw", mark, start_ms, end_ms });

export const say = (
  app: FakeApp,
  sentence: number,
  ms: number,
  stroke: Timed & Record<string, unknown>,
  rate = 24_000,
  text = "One sentence.",
): void => {
  app.send({ type: "say", sentence, text, rate, words: [], length_ms: ms, strokes: [drawing(stroke)] });
  app.voice(sentence, tone(ms, rate));
  app.send({ type: "say_done", sentence });
};

export const joinCall = async (page: Page, app: FakeApp): Promise<void> => {
  await page.getByRole("button", { name: "Join" }).click();
  await waitFor(app, "join");
  await page.evaluate(() => {
    window.listening();
  });
  app.send({ type: "call", state: "open" });
};

