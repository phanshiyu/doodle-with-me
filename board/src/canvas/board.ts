// Everything the page writes on the board goes through here, merged into what's already on it.
import {
  CaptureUpdateAction,
  isInvisiblySmallElement,
  mutateElement,
  newElementWith,
} from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import type { Link } from "../link/link";
import { poseAt } from "../player/pen";
import type { Pen } from "../player/player";
import type { Box, Stroke, ToPage } from "../protocol";
import { Changes, unitOf } from "./changes";
import { boxElements, measureLabel, receivedElements, type Element } from "./elements";
import { LabelSizes } from "./label-size";

export interface Point {
  x: number;
  y: number;
}

const REPORT_AFTER_MS = 200;
/** Where the agent's cursor rests before it has drawn anything. */
const REST: Point = { x: 760, y: 560 };

export class Board {
  readonly #api: ExcalidrawImperativeAPI;
  readonly #link: Link;
  readonly #changes = new Changes();
  readonly #sizes = new LabelSizes(measureLabel);
  readonly #aimed: (point: Point, holding: boolean) => void;
  /** Boxes the pen hasn't finished, and boxes it took away again. */
  readonly #drawing = new Set<string>();
  readonly #dropped = new Set<string>();
  #report: ReturnType<typeof setTimeout> | undefined;

  constructor(
    api: ExcalidrawImperativeAPI,
    link: Link,
    aimed: (point: Point, holding: boolean) => void,
  ) {
    this.#api = api;
    this.#link = link;
    this.#aimed = aimed;
    aimed(REST, false);
  }

  draw(pen: Pen): void {
    if (pen.type === "drop") {
      this.#drawing.delete(pen.shape);
      this.#remove(pen.shape);
      return;
    }
    const { stroke } = pen;
    if (pen.type === "finish") {
      this.#drawing.delete(stroke.shape);
      this.#box(stroke, stroke);
      this.#aimed({ x: stroke.x + stroke.width, y: stroke.y + stroke.height }, false);
      this.report();
      return;
    }
    this.#drawing.add(stroke.shape);
    const pose = poseAt(stroke, pen.pen);
    if (!pose.visible) {
      this.#aimed({ x: stroke.x, y: stroke.y }, false);
      return;
    }
    this.#box(stroke, pose);
    this.#aimed({ x: stroke.x + pose.width, y: stroke.y + pose.height }, pose.width < stroke.width);
  }

  /** The app's copy of the board. The newer version of each shape wins. */
  load({ shapes, skipped = 0 }: Extract<ToPage, { type: "board" }>): void {
    const boxes = shapes.filter((shape): shape is Box => "kind" in shape);
    const received = receivedElements(shapes.flatMap((shape) => ("kind" in shape ? [] : [shape])));
    const left = skipped + received.skipped;
    // The content stays out of the log.
    if (left > 0) console.warn(`Left out ${String(left)} shapes the page can't read.`);

    const local = new Map(this.#scene().map((element) => [element.id, element]));
    this.#changes.appHas(
      new Set([
        ...received.elements.map((element) => element.id),
        ...boxes.flatMap((box) => [box.shape, ...this.#unit(box.shape).map((element) => element.id)]),
      ]),
    );
    const newer: Element[] = [];
    for (const element of received.elements) {
      const mine = local.get(element.id);
      if (mine === undefined || mine.version <= element.version) newer.push(element);
      // The page is ahead: something sent into a dying line never arrived.
      else this.#changes.stale(element.id);
    }
    this.#write(newer, "app");
    for (const box of boxes) {
      const members = this.#unit(box.shape);
      const theirs = this.#changes.isTheirs(members);
      if (members.length === 0 || (this.#dropped.delete(box.shape) && !theirs)) {
        this.#box(box, box);
      } else if (theirs) {
        // The app still has the agent's version of a box the person has changed.
        for (const member of members) this.#changes.stale(member.id);
      }
    }
    this.report();
  }

  /** Something on the board may have changed. Reports go out once the person lets go. */
  report(): void {
    this.#report ??= setTimeout(() => {
      this.#report = undefined;
      this.#flush();
    }, REPORT_AFTER_MS);
  }

  dispose(): void {
    clearTimeout(this.#report);
  }

  #flush(): void {
    const state = this.#api.getAppState();
    if (state.cursorButton === "down") {
      this.report();
      return;
    }
    const busy = new Set(
      [state.newElement, state.multiElement, state.editingTextElement].flatMap((element) =>
        element === null ? [] : [unitOf(element)],
      ),
    );
    // A half-drawn box is nobody's news yet, unless the person has taken it.
    for (const shape of this.#drawing) {
      if (!this.#changes.isTheirs(this.#unit(shape))) busy.add(shape);
    }
    const scene = this.#scene()
      .filter((element) => element.isDeleted || !isInvisiblySmallElement(element))
      .map((element) => ({ ...element }));
    const report = this.#changes.collect(scene, busy);
    if (report.changed.length === 0 && report.removed.length === 0) return;
    if (this.#link.send({ type: "shapes", ...report })) this.#changes.sent(scene, report);
  }

  #scene(): readonly Element[] {
    return this.#api.getSceneElementsIncludingDeleted();
  }

  #unit(shape: string): Element[] {
    return this.#scene().filter((element) => unitOf(element) === shape);
  }

  #box(box: Box | Stroke, shown: { width: number; height: number; label: string }): void {
    // A box the person has touched is theirs: the pen leaves all of it alone.
    if (this.#changes.isTheirs(this.#unit(box.shape))) return;
    this.#write(boxElements(box, shown, this.#sizes.of(box)), "agent");
  }

  #write(elements: readonly Element[], by: "agent" | "app"): void {
    if (elements.length === 0) return;
    const local = new Map(this.#scene().map((element) => [element.id, element]));
    const next = new Map<string, Element>();
    /** What we meant to bind, where we also carried over what the person tied on. */
    const meant = new Map<string, Element["boundElements"]>();
    for (const element of elements) {
      const mine = local.get(element.id);
      let written = {
        ...element,
        version: by === "app" ? element.version : (mine?.version ?? 0) + 1,
        index: mine?.index ?? element.index,
      };
      const tied = by === "agent" ? (mine?.boundElements ?? []).filter((b) => b.type !== "text") : [];
      if (tied.length > 0) {
        meant.set(element.id, element.boundElements);
        written = { ...written, boundElements: [...(element.boundElements ?? []), ...tied] };
      }
      next.set(element.id, written);
    }
    this.#apply(next);
    // Excalidraw may number new elements as it takes them in, so remember what it kept.
    for (const element of this.#scene()) {
      if (!next.has(element.id)) continue;
      const bound = meant.get(element.id);
      this.#changes.wrote(bound === undefined ? element : { ...element, boundElements: bound }, by);
    }
  }

  /** Takes a half-drawn box away. The person's arrows tied to it stay, untied. */
  #remove(shape: string): void {
    const members = this.#unit(shape);
    if (members.length === 0 || this.#changes.isTheirs(members)) return;
    for (const element of this.#scene()) {
      if (element.type !== "arrow") continue;
      // In place, so that an arrow still being drawn stays the one under the pointer.
      if (element.startBinding?.elementId === shape) {
        mutateElement(element, { startBinding: null }, false);
      }
      if (element.endBinding?.elementId === shape) {
        mutateElement(element, { endBinding: null }, false);
      }
    }
    const next = new Map<string, Element>();
    for (const element of members) {
      const text = element.boundElements?.filter((bound) => bound.type === "text") ?? null;
      next.set(element.id, newElementWith(element, { isDeleted: true, boundElements: text }));
    }
    this.#apply(next);
    for (const element of next.values()) this.#changes.wrote(element, "agent");
    this.#dropped.add(shape);
    this.report();
  }

  /** Swaps in `next` by id and keeps everything else, the person's half-drawn shape included. */
  #apply(next: ReadonlyMap<string, Element>): void {
    const scene = this.#scene();
    const clean = this.#changes.clean(scene.filter((element) => !next.has(element.id)));
    const rest = new Map(next);
    const elements = scene.map((element) => {
      rest.delete(element.id);
      return next.get(element.id) ?? element;
    });
    this.#api.updateScene({
      elements: [...elements, ...rest.values()],
      captureUpdate: CaptureUpdateAction.NEVER,
    });
    this.#changes.absorb(this.#scene(), clean);
  }
}
