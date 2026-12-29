// Where an arrow tied to shapes goes once they have been moved or made another size: each tied end
// back on its shape's edge. A straight arrow stays straight from one to the other; one with bends
// keeps its shape as far as it can.
import { newElementWith } from "@excalidraw/excalidraw";
import { pointsOf, type Element, type Linear } from "./elements";
import type { Point } from "../player/pen";

/** How far off its shape a tied end stops. */
const GAP = 4;
/** Points this near to the line between its ends make an arrow straight. */
const BENT = 2;

type Box = Pick<Element, "type" | "x" | "y" | "width" | "height">;

/** A shape as it was and as it is now. */
export interface Moved {
  was: Box;
  is: Box;
}

const centre = (box: Box): Point => [box.x + box.width / 2, box.y + box.height / 2];

const changed = ({ was, is }: Moved): boolean =>
  was.x !== is.x || was.y !== is.y || was.width !== is.width || was.height !== is.height;

/** Just outside where the line from the middle of `box` to `toward` leaves it. */
function edge(box: Box, toward: Point): Point {
  const [cx, cy] = centre(box);
  const [dx, dy] = [toward[0] - cx, toward[1] - cy];
  const long = Math.hypot(dx, dy);
  if (long === 0) return [cx, cy];
  const [a, b] = [Math.max(1, box.width / 2), Math.max(1, box.height / 2)];
  const reach =
    box.type === "ellipse"
      ? 1 / Math.hypot(dx / a, dy / b)
      : box.type === "diamond"
        ? 1 / (Math.abs(dx) / a + Math.abs(dy) / b)
        : Math.min(a / Math.abs(dx), b / Math.abs(dy));
  const out = Math.min(1, reach + GAP / long);
  return [cx + dx * out, cy + dy * out];
}

/** One coordinate of an end: as far off the side it was past, or as far across as it was. */
function along(at: number, from: number, size: number, to: number, newSize: number): number {
  if (at < from) return to - (from - at);
  if (at > from + size) return to + newSize + (at - from - size);
  return to + (size === 0 ? 0 : ((at - from) / size) * newSize);
}

const carried = ([x, y]: Point, { was, is }: Moved): Point => [along(x, was.x, was.width, is.x, is.width), along(y, was.y, was.height, is.y, is.height)];

const straight = (points: readonly Point[]): boolean => {
  const [ax, ay] = points[0] ?? [0, 0];
  const [bx, by] = points.at(-1) ?? [0, 0];
  const long = Math.hypot(bx - ax, by - ay);
  return long === 0 || points.every(([x, y]) => Math.abs((bx - ax) * (y - ay) - (by - ay) * (x - ax)) / long <= BENT);
};

/** The new way of an arrow with bends: its ends go with their shapes, what lies between shares
 * the two moves, and legs that were level or upright stay so. */
function bent(old: readonly Point[], start: Point, end: Point): Point[] {
  const last = old.length - 1;
  const first = old[0] ?? start;
  const final = old[last] ?? end;
  const next = old.map(([x, y], i): Point => {
    const share = i / last;
    return [x + (start[0] - first[0]) * (1 - share) + (end[0] - final[0]) * share, y + (start[1] - first[1]) * (1 - share) + (end[1] - final[1]) * share];
  });
  const level = (i: number, j: number, axis: 0 | 1): boolean => Math.abs((old[i]?.[axis] ?? 0) - (old[j]?.[axis] ?? 0)) < 1;
  // The leg at each end, so that it leaves and arrives the way it did.
  for (const [inner, outer] of last > 1 ? [[1, 0], [last - 1, last]] : []) {
    const point = next[inner ?? 0];
    const tip = next[outer ?? 0];
    if (point === undefined || tip === undefined) continue;
    next[inner ?? 0] = [level(inner ?? 0, outer ?? 0, 0) ? tip[0] : point[0], level(inner ?? 0, outer ?? 0, 1) ? tip[1] : point[1]];
  }
  return next;
}

/** `before` as it should be now that the shapes it is tied to are where they are. Nothing when
 * neither of them has changed. */
export function rerouted(before: Linear, current: Linear, start: Moved | undefined, end: Moved | undefined): Linear | undefined {
  if (![start, end].some((each) => each !== undefined && changed(each))) return undefined;
  const old = pointsOf(before).map(([x, y]): Point => [before.x + x, before.y + y]);
  const first = old[0];
  const final = old.at(-1);
  if (first === undefined || final === undefined || old.length < 2) return undefined;
  let way: Point[];
  if (straight(old)) {
    const aimStart = start === undefined ? first : centre(start.is);
    const aimEnd = end === undefined ? final : centre(end.is);
    const a = start === undefined ? first : edge(start.is, aimEnd);
    const b = end === undefined ? final : edge(end.is, aimStart);
    way = old.map((_, i): Point => {
      const share = i / (old.length - 1);
      return [a[0] + (b[0] - a[0]) * share, a[1] + (b[1] - a[1]) * share];
    });
  } else {
    way = bent(old, start === undefined ? first : carried(first, start), end === undefined ? final : carried(final, end));
  }
  const [x, y] = way[0] ?? first;
  const points = way.map(([px, py]): Point => [px - x, py - y]);
  const xs = points.map(([px]) => px);
  const ys = points.map(([, py]) => py);
  const moved = newElementWith(current, { x, y, width: Math.max(...xs) - Math.min(...xs), height: Math.max(...ys) - Math.min(...ys) });
  return Object.assign({}, moved, { points });
}
