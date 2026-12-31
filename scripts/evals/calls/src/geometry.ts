// What the board looks like, worked out from the elements the page really drew.

import type { Board, Item } from "./trace.ts";

export interface Rect {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

/** How near an arrow's end has to be to a thing to count as touching it, in board pixels. */
export const TOUCH = 14;
/** Overlaps smaller than this on either side are only edges meeting. */
const EDGE = 4;
/** Two arrows lying along each other for at least this long are on top of each other. */
const ALONG = 24;
/** Two arrows that leave one thing, or reach one, may share this much before they part. */
const STUB = 40;

export const SHAPES = new Set(["rectangle", "ellipse", "diamond"]);

export const isShape = (item: Item): boolean => SHAPES.has(item.type);
/** A line that is part of a drawn form (a person's arms, a table's rule) belongs to a group; a connector does not. */
export const isArrow = (item: Item): boolean =>
  item.type === "arrow" || (item.type === "line" && item.groups.length === 0 && !closed(item));
/** A line that comes back to where it began: a ring, not a connector. */
const closed = (item: Item): boolean => {
  const first = item.points[0];
  const last = item.points.at(-1);
  if (first === undefined || last === undefined) return false;
  // A connector has a few points; a hand-drawn ring has many, and may not quite meet itself.
  return item.points.length >= 10 || (item.points.length > 3 && Math.hypot(first[0] - last[0], first[1] - last[1]) < 12);
};
export const isWords = (item: Item): boolean => item.type === "text";

export const rect = (item: Item): Rect => ({ x: item.x, y: item.y, w: item.width, h: item.height });

const overlapOf = (a: Rect, b: Rect): { w: number; h: number } => ({
  w: Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x),
  h: Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y),
});

export const inside = (inner: Rect, outer: Rect, slack = 3): boolean =>
  inner.x >= outer.x - slack &&
  inner.y >= outer.y - slack &&
  inner.x + inner.w <= outer.x + outer.w + slack &&
  inner.y + inner.h <= outer.y + outer.h + slack;

/** Whether two shapes lie on each other, as opposed to one holding the other or touching. */
export const onEachOther = (a: Rect, b: Rect, aFilled = false, bFilled = false): boolean => {
  const { w, h } = overlapOf(a, b);
  if (w <= EDGE || h <= EDGE) return false;
  // One that holds the other is an area with things in it, unless they are the same size. A shape
  // with a background hides what is under it, so it holds nothing.
  const larger = (outer: Rect, inner: Rect, filled: boolean): boolean =>
    !filled && inside(inner, outer) && outer.w * outer.h > inner.w * inner.h * 1.15;
  return !larger(a, b, aFilled) && !larger(b, a, bFilled);
};

/** The things of the board that are one thing to look at: a shape with what is drawn as its parts. */
export interface Unit {
  readonly id: string;
  readonly label: string;
  readonly box: Rect;
  readonly members: readonly Item[];
  /** Some member has a background. */
  readonly filled: boolean;
}

export const textOf = (board: Board, shape: Item): string =>
  board
    .filter((t) => isWords(t) && t.containerId === shape.id)
    .map((t) => t.text)
    .join(" ")
    .trim();

/** Shapes that move as one are one unit, named after their first member. Labels belong to their shape. */
export const units = (board: Board): readonly Unit[] => {
  const shapes = board.filter((i) => isShape(i) || i.type === "freedraw");
  const byGroup = new Map<string, Item[]>();
  const alone: Item[] = [];
  for (const shape of shapes) {
    const group = shape.groups[0];
    if (group === undefined) alone.push(shape);
    else byGroup.set(group, [...(byGroup.get(group) ?? []), shape]);
  }
  const make = (id: string, members: readonly Item[]): Unit => {
    const left = Math.min(...members.map((m) => m.x));
    const top = Math.min(...members.map((m) => m.y));
    const right = Math.max(...members.map((m) => m.x + m.width));
    const bottom = Math.max(...members.map((m) => m.y + m.height));
    const label = members
      .map((m) => textOf(board, m))
      .filter((t) => t !== "")
      .join(" ");
    return { id, label, box: { x: left, y: top, w: right - left, h: bottom - top }, members, filled: members.some((m) => m.filled) };
  };
  return [...alone.map((s) => make(s.id, [s])), ...[...byGroup.entries()].map(([g, m]) => make(m[0]?.id ?? g, m))];
};

export type FormName = "database" | "queue" | "cache" | "storage";

/**
 * What the page built a unit out of plain shapes to look like: a database, a queue, a cache or a
 * storage. Its words may say something else ("Photo details"), but its shape says what it is.
 */
export const formOf = (board: Board, unit: Unit): FormName | undefined => {
  const base = unit.members.find((m) => m.type === "rectangle" && !m.id.includes("~"));
  if (base === undefined) return undefined;
  const parts = board.filter((i) => i.id.startsWith(`${base.id}~a`));
  const rects = parts.filter((p) => p.type === "rectangle");
  if (parts.length === 2 && rects.length === 2) return "cache";
  const oval = parts.find((p) => p.type === "ellipse");
  const lines = parts.filter((p) => p.type === "line");
  if (oval === undefined) return undefined;
  // A queue has two bars and a round end as wide as a finger; a cylinder's lid is as wide as it.
  if (lines.length >= 3 && oval.width < 40 && oval.height > base.height * 0.8) return "queue";
  const body = lines[0];
  if (lines.length === 1 && body !== undefined && oval.height <= 24 && oval.width >= base.width * 0.9) {
    // The bottom of a storage is a little narrower than its lid; a database's is as wide.
    const inset = (body.points[1]?.[0] ?? 0) / Math.max(1, base.width);
    return inset > 0.05 ? "storage" : "database";
  }
  return undefined;
};

/** Whether `item` is part of this unit, as a member or as a label in one. */
export const partOf = (unit: Unit, item: Item): boolean =>
  unit.members.some((m) => m.id === item.id || item.containerId === m.id);

export const touches = (point: readonly [number, number], box: Rect, slack = TOUCH): boolean =>
  point[0] >= box.x - slack &&
  point[0] <= box.x + box.w + slack &&
  point[1] >= box.y - slack &&
  point[1] <= box.y + box.h + slack;

/** The unit an end of an arrow touches, taking the smallest when several do: a thing in an area. */
export const endOn = (point: readonly [number, number] | undefined, all: readonly Unit[]): Unit | undefined => {
  if (point === undefined) return undefined;
  const near = all.filter((u) => touches(point, u.box));
  const size = (u: Unit): number => u.box.w * u.box.h;
  return near.sort((a, b) => size(a) - size(b))[0];
};

type Segment = readonly [readonly [number, number], readonly [number, number]];

export const segments = (arrow: Item): readonly Segment[] => {
  const points = arrow.points.map((p): readonly [number, number] => [arrow.x + p[0], arrow.y + p[1]]);
  return points.slice(1).flatMap((p, i): Segment[] => {
    const q = points[i];
    return q === undefined ? [] : [[q, p]];
  });
};

/** How much of two arrows lies along each other: both near-parallel and within 6 px. */
export const alongEach = (a: Item, b: Item): number => {
  let total = 0;
  for (const [p, q] of segments(a)) {
    for (const [r, s] of segments(b)) {
      const lengthA = Math.hypot(q[0] - p[0], q[1] - p[1]);
      const lengthB = Math.hypot(s[0] - r[0], s[1] - r[1]);
      if (lengthA < 1 || lengthB < 1) continue;
      const cross = Math.abs((q[0] - p[0]) * (s[1] - r[1]) - (q[1] - p[1]) * (s[0] - r[0])) / (lengthA * lengthB);
      if (cross > 0.05) continue;
      const nx = -(q[1] - p[1]) / lengthA;
      const ny = (q[0] - p[0]) / lengthA;
      const gap = Math.max(Math.abs((r[0] - p[0]) * nx + (r[1] - p[1]) * ny), Math.abs((s[0] - p[0]) * nx + (s[1] - p[1]) * ny));
      if (gap > 6) continue;
      const ux = (q[0] - p[0]) / lengthA;
      const uy = (q[1] - p[1]) / lengthA;
      const from = Math.max(0, Math.min((r[0] - p[0]) * ux + (r[1] - p[1]) * uy, (s[0] - p[0]) * ux + (s[1] - p[1]) * uy));
      const to = Math.min(lengthA, Math.max((r[0] - p[0]) * ux + (r[1] - p[1]) * uy, (s[0] - p[0]) * ux + (s[1] - p[1]) * uy));
      total += Math.max(0, to - from);
    }
  }
  return total;
};

export const onTopOfEachOther = (a: Item, b: Item): boolean => {
  const ends = [a.startId, a.endId].filter((id) => id !== undefined);
  const shared = [b.startId, b.endId].some((id) => id !== undefined && ends.includes(id));
  const along = alongEach(a, b);
  return shared ? along > STUB : along >= ALONG;
};

/** Whether a straight line goes through the inside of a box (Liang and Barsky). */
export const goesThrough = (a: readonly [number, number], b: readonly [number, number], box: Rect): boolean => {
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  let enter = 0;
  let leave = 1;
  for (const [p, q] of [
    [-dx, a[0] - box.x],
    [dx, box.x + box.w - a[0]],
    [-dy, a[1] - box.y],
    [dy, box.y + box.h - a[1]],
  ] as const) {
    if (Math.abs(p) < 1e-9) {
      if (q <= 0) return false;
    } else if (p < 0) enter = Math.max(enter, q / p);
    else leave = Math.min(leave, q / p);
  }
  return enter < leave;
};

/** A box grown by `by` on every side, or shrunk when it is negative. */
export const grown = (box: Rect, by: number): Rect => ({
  x: box.x - by,
  y: box.y - by,
  w: Math.max(0, box.w + 2 * by),
  h: Math.max(0, box.h + 2 * by),
});

/** The share of `inner` that lies on `outer`, from 0 to 1. */
export const shareOn = (inner: Rect, outer: Rect): number => {
  const { w, h } = overlapOf(inner, outer);
  return w > 0 && h > 0 ? (w * h) / Math.max(1, inner.w * inner.h) : 0;
};
