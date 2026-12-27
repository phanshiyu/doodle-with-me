// Everything the page writes on the board goes through here, merged into what's already on it.
import { CaptureUpdateAction, isInvisiblySmallElement, newElementWith } from "@excalidraw/excalidraw";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import type { Link } from "../link/link";
import { poseAt } from "../player/pen";
import type { Pen } from "../player/player";
import type { Box, ToPage } from "../protocol";
import { Changes } from "./changes";
import { boxElements, labelId, receivedElements, type Element } from "./elements";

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
  readonly #aimed: (point: Point, holding: boolean) => void;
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
      this.#remove(pen.shape);
      return;
    }
    const { stroke } = pen;
    const pose = pen.type === "finish" ? undefined : poseAt(stroke, pen.pen);
    if (pose?.visible === false) {
      this.#aimed({ x: stroke.x, y: stroke.y }, false);
      return;
    }
    this.#write(boxElements(stroke, pose), "agent");
    this.#aimed(
      { x: stroke.x + (pose?.width ?? stroke.width), y: stroke.y + (pose?.height ?? stroke.height) },
      pose !== undefined && pose.width < stroke.width,
    );
  }

  /** The app's copy of the board. The newer version of each shape wins. */
  load(shapes: Extract<ToPage, { type: "board" }>["shapes"]): void {
    const boxes = shapes.filter((shape): shape is Box => "kind" in shape);
    const rest = shapes.flatMap((shape) => ("kind" in shape ? [] : [shape]));
    const local = new Map(this.#scene().map((element) => [element.id, element]));
    const ids = new Set([
      ...rest.map((element) => element.id),
      ...boxes.flatMap((box) => [box.shape, labelId(box.shape)]),
    ]);
    this.#changes.appHas(ids);
    for (const element of receivedElements(rest)) {
      const mine = local.get(element.id);
      if (mine === undefined || mine.version <= element.version) this.#write([element], "app");
    }
    for (const box of boxes) {
      if (!local.has(box.shape)) this.#write(boxElements(box), "agent");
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
        element === null ? [] : [element.id],
      ),
    );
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

  #write(elements: Element[], by: "agent" | "app"): void {
    const scene = this.#scene();
    const local = new Map(scene.map((element) => [element.id, element]));
    const next = new Map<string, Element>();
    for (const element of elements) {
      const mine = local.get(element.id);
      // A shape the person has touched is theirs: the pen leaves it alone.
      if (by === "agent" && mine !== undefined && this.#changes.isTheirs(mine)) return;
      next.set(element.id, {
        ...element,
        version: by === "app" ? element.version : (mine?.version ?? 0) + 1,
        index: mine?.index ?? element.index,
      });
    }
    this.#apply(scene, next);
    // Excalidraw may number new elements as it takes them in, so remember what it kept.
    for (const element of this.#scene()) {
      if (next.has(element.id)) this.#changes.wrote(element, by);
    }
  }

  #remove(shape: string): void {
    const scene = this.#scene();
    const next = new Map<string, Element>();
    for (const element of scene) {
      if (element.id !== shape && element.id !== labelId(shape)) continue;
      if (element.isDeleted || this.#changes.isTheirs(element)) continue;
      next.set(element.id, newElementWith(element, { isDeleted: true }));
    }
    if (next.size === 0) return;
    this.#apply(scene, next);
    for (const element of next.values()) this.#changes.wrote(element, "agent");
  }

  /** Swaps in `next` by id and keeps everything else, the person's half-drawn shape included. */
  #apply(scene: readonly Element[], next: ReadonlyMap<string, Element>): void {
    const rest = new Map(next);
    const elements = scene.map((element) => {
      rest.delete(element.id);
      return next.get(element.id) ?? element;
    });
    this.#api.updateScene({
      elements: [...elements, ...rest.values()],
      captureUpdate: CaptureUpdateAction.NEVER,
    });
  }
}
