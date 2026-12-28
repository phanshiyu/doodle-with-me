// What a change the person asked for makes of one of their shapes, part of the way and at the end.
import { newElementWith } from "@excalidraw/excalidraw";
import type { Change } from "../protocol";
import { FILL, LINE, measureLabel, pointsOf, type Element } from "./elements";

/** The smallest words are made to fit a smaller shape. */
const SMALLEST = 8;
/** How far a tied arrow stops short of its shape. */
const GAP = 4;
const FILLED = new Set(["rectangle", "ellipse", "diamond"]);

const mix = (from: number, to: number, k: number): number => from + (to - from) * k;

/** `old` with its change, `k` of the way. What can't be had in part comes at the end. */
export function changed(old: Element, change: Change, k: number): Element {
  const [x, y] = change.at ?? [old.x, old.y];
  const [width, height] = change.size ?? [old.width, old.height];
  const moved = newElementWith(old, {
    x: mix(old.x, x, k),
    y: mix(old.y, y, k),
    width: mix(old.width, width, k),
    height: mix(old.height, height, k),
    ...(change.erase === true ? { opacity: old.opacity * (1 - k), isDeleted: k >= 1 } : {}),
  });
  if (k < 1) return moved;
  return worded(tied(coloured(moved, change), change), change);
}

const coloured = (element: Element, change: Change): Element => {
  if (change.colour === undefined) return element;
  return FILLED.has(element.type)
    ? newElementWith(element, { backgroundColor: FILL[change.colour], fillStyle: "solid" })
    : newElementWith(element, { strokeColor: LINE[change.colour] });
};

const tied = (element: Element, change: Change): Element => {
  if (element.type !== "arrow" || change.points === undefined) return element;
  const xs = change.points.map(([x]) => x);
  const ys = change.points.map(([, y]) => y);
  const bind = (id: string | undefined) => (id === undefined ? null : { elementId: id, focus: 0, gap: GAP });
  return {
    ...newElementWith(element, {
      width: Math.max(...xs) - Math.min(...xs),
      height: Math.max(...ys) - Math.min(...ys),
      startBinding: bind(change.ends?.[0]),
      endBinding: bind(change.ends?.[1]),
    }),
    points: change.points,
  };
};

/** New words for a loose text. */
const worded = (element: Element, change: Change): Element => {
  if (element.type !== "text" || change.text === undefined) return element;
  return rewritten(element, change.text, element.fontSize);
};

const rewritten = (element: Extract<Element, { type: "text" }>, text: string, fontSize: number): Element => {
  const lines = text.split("\n").length;
  return newElementWith(element, {
    text,
    originalText: text,
    fontSize,
    width: Math.max(...text.split("\n").map((line) => measureLabel(line, fontSize))),
    height: fontSize * element.lineHeight * lines,
  });
};

/** The words written in a shape, which go where it goes and are fitted to it. */
export function labelled(label: Element, from: Element, to: Element, change: Change, done: boolean): Element {
  if (label.type !== "text") return label;
  const [dx, dy] = [to.x + to.width / 2 - from.x - from.width / 2, to.y + to.height / 2 - from.y - from.height / 2];
  if (change.erase === true) return newElementWith(label, { opacity: to.opacity, isDeleted: to.isDeleted });
  let next: Element = label;
  if (done && change.text !== undefined && to.type !== "text") {
    const room = to.type === "arrow" ? Number.POSITIVE_INFINITY : to.width - 12;
    const wide = measureLabel(change.text, label.fontSize);
    const size = wide > room ? Math.max(SMALLEST, Math.floor((label.fontSize * room) / wide)) : label.fontSize;
    next = rewritten(label, change.text, size);
  }
  const coloured = !done || change.colour === undefined || FILLED.has(to.type) ? next : newElementWith(next, { strokeColor: LINE[change.colour] });
  return newElementWith(coloured, {
    x: label.x + dx - (coloured.width - label.width) / 2,
    y: label.y + dy - (coloured.height - label.height) / 2,
  });
}

/** A line or freehand stroke that is made larger or smaller takes its points with it. */
export function scaled(old: Element, to: Element): Element {
  if (old.width === 0 || old.height === 0 || (old.type !== "line" && old.type !== "freedraw")) return to;
  const [across, down] = [to.width / old.width, to.height / old.height];
  if (across === 1 && down === 1) return to;
  return Object.assign({}, to, { points: pointsOf(old).map(([x, y]) => [x * across, y * down]) });
}

/** A shape moved outside its frame would be cut off by it, so it is taken out of the frame, as
 * when it is dragged out by hand. */
export function unframe(next: Map<string, Element>, now: ReadonlyMap<string, Element>): void {
  for (const [id, element] of next) {
    const frame = element.frameId === null ? undefined : (next.get(element.frameId) ?? now.get(element.frameId));
    if (frame === undefined) continue;
    const inside = element.x >= frame.x && element.y >= frame.y && element.x + element.width <= frame.x + frame.width && element.y + element.height <= frame.y + frame.height;
    if (!inside) next.set(id, newElementWith(element, { frameId: null }));
  }
}
