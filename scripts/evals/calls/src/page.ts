// The person's browser: the real board page, joined to the app, and what the person does in it.
// What the page really drew is read from what it tells the app, never from the app's own notes.

import { Buffer } from "node:buffer";

import { chromium } from "../../../../board/node_modules/@playwright/test/index.mjs";
import type { Browser, Page } from "@playwright/test";

import { field, isObj, list, num, obj, parse, text, type Obj } from "./json.ts";
import { norm } from "./score.ts";
import type { Board, Item, Moment } from "./trace.ts";

/** `sound` is a WAV file for the pretend microphone to play over and over: without one it beeps. */
export const launch = (sound?: string): Promise<Browser> =>
  chromium.launch({
    args: [
      "--use-fake-ui-for-media-stream",
      "--use-fake-device-for-media-stream",
      ...(sound === undefined ? [] : [`--use-file-for-fake-audio-capture=${sound}`]),
      "--autoplay-policy=no-user-gesture-required",
    ],
  });

const pairs = (value: unknown): readonly (readonly [number, number])[] =>
  list(value).flatMap((point) => {
    const [x, y] = list(point);
    return typeof x === "number" && typeof y === "number" ? [[x, y] as const] : [];
  });

/** An Excalidraw element as the page sends it, read into what the scorer needs. */
export const item = (raw: unknown): Item => {
  const e = obj(raw);
  const x = num(e["x"]);
  const y = num(e["y"]);
  const points = pairs(e["points"]);
  const last = points.at(-1);
  const first = points[0];
  const start = field(e["startBinding"], "elementId");
  const end = field(e["endBinding"], "elementId");
  const container = e["containerId"];
  return {
    id: text(e["id"]),
    type: text(e["type"]),
    x,
    y,
    width: num(e["width"]),
    height: num(e["height"]),
    text: text(e["text"]),
    groups: list(e["groupIds"]).flatMap((g) => (typeof g === "string" ? [g] : [])),
    containerId: typeof container === "string" ? container : undefined,
    boundTo: list(e["boundElements"]).flatMap((b) => (typeof field(b, "id") === "string" ? [text(field(b, "id"))] : [])),
    from: first === undefined ? undefined : [x + first[0], y + first[1]],
    to: last === undefined ? undefined : [x + last[0], y + last[1]],
    startId: typeof start === "string" ? start : undefined,
    endId: typeof end === "string" ? end : undefined,
    points,
    filled: typeof e["backgroundColor"] === "string" && e["backgroundColor"] !== "transparent",
    mine: true,
  };
};

export interface Seen {
  readonly t: number;
  readonly kind: "sent" | "received";
  readonly message: Obj;
}

export class Person {
  private readonly items = new Map<string, Item>();
  /** Everything the page sent or got, with the time. */
  readonly seen: Seen[] = [];
  /** The board after each change. */
  readonly history: Moment[] = [];
  private readonly listeners: ((seen: Seen) => void)[] = [];

  readonly page: Page;
  private readonly clock: () => number;

  constructor(page: Page, clock: () => number) {
    this.page = page;
    this.clock = clock;
    page.on("websocket", (socket) => {
      socket.on("framesent", (frame) => {
        this.take("sent", frame.payload);
      });
      socket.on("framereceived", (frame) => {
        this.take("received", frame.payload);
      });
    });
  }

  onSeen(listener: (seen: Seen) => void): void {
    this.listeners.push(listener);
  }

  private take(kind: "sent" | "received", payload: string | Buffer): void {
    if (typeof payload !== "string") return;
    const message = parse(payload);
    if (!isObj(message)) return;
    const seen: Seen = { t: this.clock(), kind, message };
    this.seen.push(seen);
    const type = text(message["type"]);
    if (kind === "sent" && (type === "shapes" || type === "drawn")) {
      const changed: string[] = [];
      for (const raw of list(message["changed"])) {
        const element = item(raw);
        this.items.set(element.id, element);
        changed.push(element.id);
      }
      for (const id of list(message["removed"])) {
        this.items.delete(text(id));
        changed.push(text(id));
      }
      this.history.push({ t: seen.t, board: [...this.items.values()], by: type, changed });
    } else if (kind === "received" && type === "board") {
      this.items.clear();
      for (const raw of list(message["shapes"])) {
        const element = item(raw);
        this.items.set(element.id, element);
      }
    }
    for (const listener of this.listeners) listener(seen);
  }

  /** The board as the page has it now. */
  board(): Board {
    return [...this.items.values()];
  }

  async join(link: string): Promise<void> {
    await this.page.goto(link);
    await this.page.getByRole("button", { name: /^join/i }).first().click();
  }

  /** How the board is laid on the screen right now, read from the page's own state. */
  private async lay(): Promise<{ scrollX: number; scrollY: number; zoom: number; left: number; top: number }> {
    const found: unknown = await this.page.evaluate(() => {
      const root = document.querySelector(".excalidraw");
      if (root === null) return null;
      const key = Object.keys(root).find((k) => k.startsWith("__reactFiber$"));
      if (key === undefined) return null;
      let fiber: unknown = Reflect.get(root, key);
      while (typeof fiber === "object" && fiber !== null) {
        const node: unknown = Reflect.get(fiber, "stateNode");
        const state: unknown = typeof node === "object" && node !== null ? Reflect.get(node, "state") : undefined;
        if (typeof state === "object" && state !== null && "scrollX" in state && "zoom" in state) {
          const zoom: unknown = Reflect.get(state, "zoom");
          const read = (key: string): unknown => Reflect.get(state, key);
          const scale: unknown = typeof zoom === "object" && zoom !== null ? Reflect.get(zoom, "value") : 1;
          return { scrollX: read("scrollX"), scrollY: read("scrollY"), zoom: scale, left: read("offsetLeft"), top: read("offsetTop") };
        }
        fiber = Reflect.get(fiber, "return");
      }
      return null;
    });
    const f = obj(found);
    return { scrollX: num(f["scrollX"]), scrollY: num(f["scrollY"]), zoom: num(f["zoom"], 1), left: num(f["left"]), top: num(f["top"]) };
  }

  /** Where a point of the board is on the screen. */
  async screen(x: number, y: number): Promise<{ x: number; y: number }> {
    const l = await this.lay();
    return { x: l.left + (x + l.scrollX) * l.zoom, y: l.top + (y + l.scrollY) * l.zoom };
  }

  /** The words of a thing on the board, found by what they say: where a hand takes hold of it. */
  private words(label: string): Item | undefined {
    const wanted = norm(label);
    const all = [...this.items.values()].filter((i) => i.type === "text");
    return all.find((i) => norm(i.text) === wanted) ?? all.find((i) => norm(i.text).startsWith(wanted));
  }

  /** The shape the words sit in, or the words themselves. */
  private body(label: string): Item | undefined {
    const words = this.words(label);
    return words?.containerId === undefined ? words : (this.items.get(words.containerId) ?? words);
  }

  private async hold(label: string): Promise<{ x: number; y: number } | undefined> {
    const words = this.words(label);
    return words === undefined ? undefined : this.screen(words.x + words.width / 2, words.y + words.height / 2);
  }

  /** Whether something with these words is on the board. */
  has(label: string): boolean {
    return this.words(label) !== undefined;
  }

  /** A spot in the bottom right of the screen, as a point of the board: nothing should be there after `fit`. */
  async corner(): Promise<{ x: number; y: number }> {
    const l = await this.lay();
    const size = this.page.viewportSize() ?? { width: 1280, height: 800 };
    return { x: (size.width * 0.82 - l.left) / l.zoom - l.scrollX, y: (size.height * 0.7 - l.top) / l.zoom - l.scrollY };
  }

  /** Where a thing is, by its words. */
  where(label: string): { x: number; y: number; width: number; height: number } | undefined {
    return this.body(label);
  }

  /** Drags a thing by its words, by a distance in board units, with a hand: a few steps. */
  async drag(label: string, dx: number, dy: number): Promise<boolean> {
    const from = await this.hold(label);
    const words = this.words(label);
    if (from === undefined || words === undefined) return false;
    const to = await this.screen(words.x + words.width / 2 + dx, words.y + words.height / 2 + dy);
    await this.page.mouse.move(from.x, from.y);
    await this.page.mouse.down();
    await this.page.mouse.move(to.x, to.y, { steps: 8 });
    await this.page.mouse.up();
    return true;
  }

  /** Selects a thing, then pulls its bottom right corner out by a distance. */
  async resize(label: string, dx: number, dy: number): Promise<boolean> {
    const at = await this.hold(label);
    const thing = this.body(label);
    if (at === undefined || thing === undefined) return false;
    await this.page.mouse.click(at.x, at.y);
    const corner = await this.screen(thing.x + thing.width, thing.y + thing.height);
    const to = await this.screen(thing.x + thing.width + dx, thing.y + thing.height + dy);
    await this.page.mouse.move(corner.x, corner.y);
    await this.page.mouse.down();
    await this.page.mouse.move(to.x, to.y, { steps: 8 });
    await this.page.mouse.up();
    return true;
  }

  async select(label: string): Promise<boolean> {
    const at = await this.hold(label);
    if (at === undefined) return false;
    await this.page.mouse.click(at.x, at.y);
    return true;
  }

  /** The ids of the things on the board that these words are in or are. */
  idsOf(label: string): readonly string[] {
    const words = this.words(label);
    return words === undefined ? [] : [words.id, ...(words.containerId === undefined ? [] : [words.containerId])];
  }

  /** Zooms out until everything on the board is on the screen, as a person does before they rearrange. */
  async fit(): Promise<void> {
    await this.page.mouse.click(5, 400);
    await this.page.keyboard.press("Shift+Digit1");
    await this.page.waitForTimeout(900);
  }

  async press(key: string): Promise<void> {
    await this.page.keyboard.press(key);
  }

  async hangUp(): Promise<void> {
    await this.page.getByRole("button", { name: /hang up/i }).first().click({ timeout: 3_000 }).catch(() => undefined);
  }

}
