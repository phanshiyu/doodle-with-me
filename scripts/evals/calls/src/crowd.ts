// Lines that are too close to something, worked out from what the page really drew. The same
// numbers as the app's own check (`app/src/scene/crowd.rs`), so a replay and the app agree.

import { endOn, grown, inside, isArrow, isWords, rect, segments, units, type Rect, type Unit } from "./geometry.ts";
import type { Board, Item } from "./trace.ts";

/** The least room between two arrows that run the same way for RUN or more. */
export const APART = 24;
/** The room wished for. */
export const WISHED = 32;
/** Shorter than this, two arrows may stand 16 px apart. */
export const RUN = 40;
/** The least room between an arrow and the side of a thing it doesn't join. */
export const BY_THING = 24;
/** The least room between an arrow and the border of an area. */
export const BY_AREA = 16;
/** The room kept round the words of an arrow. */
export const AROUND_WORDS = 8;
/** A way round an area is taken when it is at most this much longer. */
export const AROUND_AT_MOST = 1.5;
const GRAZE = 8;
const PARALLEL = 0.1;
const ROUND_ROOM = 16;

type Point = readonly [number, number];
type Stretch = readonly [Point, Point];

/** A way as straight stretches: points on a line with their neighbours are dropped. */
export const stretches = (arrow: Item): readonly Stretch[] => {
  const points: Point[] = [];
  for (const p of arrow.points.map((q): Point => [arrow.x + q[0], arrow.y + q[1]])) {
    const last = points.at(-1);
    if (last !== undefined && Math.hypot(last[0] - p[0], last[1] - p[1]) < 0.5) continue;
    const a = points.at(-2);
    const b = points.at(-1);
    if (a !== undefined && b !== undefined) {
      const side = (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
      const ahead = (b[0] - a[0]) * (p[0] - b[0]) + (b[1] - a[1]) * (p[1] - b[1]) > 0;
      if (Math.abs(side) < 1 && ahead) points.pop();
    }
    points.push(p);
  }
  return points.slice(1).flatMap((p, i): Stretch[] => {
    const q = points[i];
    return q === undefined ? [] : [[q, p]];
  });
};

/** How far two stretches that run the same way lie side by side, and the mean distance between them. */
const besideEach = ([p, q]: Stretch, [r, s]: Stretch): { run: number; gap: number } | undefined => {
  const dx = q[0] - p[0];
  const dy = q[1] - p[1];
  const ex = s[0] - r[0];
  const ey = s[1] - r[1];
  const la = Math.hypot(dx, dy);
  const lb = Math.hypot(ex, ey);
  if (la < 1 || lb < 1 || Math.abs(dx * ey - dy * ex) > PARALLEL * la * lb) return undefined;
  const ux = dx / la;
  const uy = dy / la;
  const along = (a: Point): number => (a[0] - p[0]) * ux + (a[1] - p[1]) * uy;
  const off = (a: Point): number => Math.abs((a[0] - p[0]) * -uy + (a[1] - p[1]) * ux);
  const from = Math.max(0, Math.min(along(r), along(s)));
  const to = Math.min(la, Math.max(along(r), along(s)));
  return to > from ? { run: to - from, gap: (off(r) + off(s)) / 2 } : undefined;
};

/** The longest run side by side under `limit`, the length of all runs under it, and the closest. */
export const sideBySide = (a: Item, b: Item, limit: number): { longest: number; total: number; closest: number } | undefined => {
  let longest = 0;
  let total = 0;
  let closest = Infinity;
  const theirs = stretches(b);
  for (const one of stretches(a)) {
    let here = 0;
    for (const other of theirs) {
      const found = besideEach(one, other);
      if (found !== undefined && found.gap < limit) {
        here += found.run;
        closest = Math.min(closest, found.gap);
      }
    }
    longest = Math.max(longest, here);
    total += here;
  }
  return longest > 0 ? { longest, total, closest } : undefined;
};

/** How much of a stretch lies within `room` of a box's outside, and how near it comes. */
const nearBox = ([a, b]: Stretch, box: Rect, room: number): { run: number; gap: number } | undefined => {
  const zone = grown(box, room);
  const dx = b[0] - a[0];
  const dy = b[1] - a[1];
  let enter = 0;
  let leave = 1;
  for (const [p, q] of [
    [-dx, a[0] - zone.x],
    [dx, zone.x + zone.w - a[0]],
    [-dy, a[1] - zone.y],
    [dy, zone.y + zone.h - a[1]],
  ] as const) {
    if (Math.abs(p) < 1e-9) {
      if (q <= 0) return undefined;
    } else if (p < 0) enter = Math.max(enter, q / p);
    else leave = Math.min(leave, q / p);
  }
  if (enter >= leave) return undefined;
  const distance = (x: number, y: number): number => Math.hypot(Math.max(box.x - x, x - box.x - box.w, 0), Math.max(box.y - y, y - box.y - box.h, 0));
  let gap = Infinity;
  for (let step = 0; step <= 8; step += 1) {
    const t = enter + ((leave - enter) * step) / 8;
    gap = Math.min(gap, distance(a[0] + dx * t, a[1] + dy * t));
  }
  return { run: (leave - enter) * Math.hypot(dx, dy), gap };
};

const crossesBox = (arrow: Item, box: Rect): boolean => stretches(arrow).some((s) => crosses(s, box));

/** Whether the straight line goes through the inside of the box. */
const crosses = ([a, b]: Stretch, box: Rect): boolean => {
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

const lengthOf = (list: readonly Stretch[]): number => list.reduce((sum, [a, b]) => sum + Math.hypot(b[0] - a[0], b[1] - a[1]), 0);

/** The shorter walk round a box grown by the room kept, from one point to another. */
const walkRound = (area: Rect, from: Point, to: Point): number => {
  const ring = grown(area, ROUND_ROOM);
  const place = ([x, y]: Point): number => {
    const cx = Math.min(Math.max(x, ring.x), ring.x + ring.w);
    const cy = Math.min(Math.max(y, ring.y), ring.y + ring.h);
    const sides: readonly (readonly [number, number])[] = [
      [cy - ring.y, 0],
      [ring.x + ring.w - cx, 1],
      [ring.y + ring.h - cy, 2],
      [cx - ring.x, 3],
    ];
    const near = [...sides].sort((a, b) => a[0] - b[0])[0]?.[1] ?? 0;
    if (near === 0) return cx - ring.x;
    if (near === 1) return ring.w + (cy - ring.y);
    if (near === 2) return ring.w + ring.h + (ring.x + ring.w - cx);
    return 2 * ring.w + ring.h + (ring.y + ring.h - cy);
  };
  const outside = (p: Point): number => Math.max(ROUND_ROOM, Math.hypot(Math.max(ring.x - p[0], p[0] - ring.x - ring.w, 0), Math.max(ring.y - p[1], p[1] - ring.y - ring.h, 0)));
  const whole = 2 * (ring.w + ring.h);
  const apart = Math.abs(place(from) - place(to));
  return Math.min(apart, whole - apart) + outside(from) + outside(to);
};

/** Whether a way round an area that an arrow crosses would be at most half as long again. */
export const wayRound = (arrow: Item, area: Rect): boolean => {
  const list = stretches(arrow);
  const inner = grown(area, -3);
  const hits = list.flatMap((s, i) => (crosses(s, inner) ? [i] : []));
  const first = hits[0];
  const last = hits.at(-1);
  if (first === undefined || last === undefined) return false;
  const start = list[first]?.[0];
  const end = list[last]?.[1];
  if (start === undefined || end === undefined) return false;
  const total = lengthOf(list);
  return total - lengthOf(list.slice(first, last + 1)) + walkRound(area, start, end) <= total * AROUND_AT_MOST;
};

export interface Crowd {
  readonly arrows: number;
  /** Pairs of arrows under APART for RUN or more. */
  readonly closePairs: number;
  /** Their length under APART, all together. */
  readonly closePx: number;
  readonly wishPairs: number;
  /** Arrows along a thing they don't join, or the border of an area. */
  readonly beside: number;
  /** Arrows through an area that isn't theirs, however long the way round. */
  readonly through: number;
  /** Of those, the ones with a way round at most half as long again. */
  readonly avoidable: number;
  /** Words within 8 px of another arrow or a thing. */
  readonly nearWords: number;
  /** Words that don't stand on their own arrow. */
  readonly wordsOff: number;
  readonly worst: { readonly close: string; readonly beside: string; readonly through: string; readonly words: string };
}

const nameOf = (u: Unit | undefined): string => (u === undefined ? "nothing" : u.label === "" ? u.id : u.label);

/** A unit is an area when it holds another unit and is not filled. */
const areasOf = (all: readonly Unit[]): readonly Unit[] =>
  all.filter((u) => !u.filled && all.some((o) => o.id !== u.id && inside(o.box, u.box) && u.box.w * u.box.h > o.box.w * o.box.h * 1.15));

/** Every closeness on a board, for the arrows with both ends on something. */
export const crowd = (board: Board, skip: (arrow: Item) => boolean = () => false): Crowd => {
  const all = units(board);
  const areas = areasOf(all);
  const isArea = (u: Unit): boolean => areas.some((a) => a.id === u.id);
  const things = all.filter((u) => !isArea(u));
  const arrows = board.filter((a) => isArrow(a) && a.points.length >= 2 && !skip(a));
  const label = (a: Item): string => `${nameOf(endOn(a.from, all))} > ${nameOf(endOn(a.to, all))}`;
  // An area is an arrow's own when it holds an end, or is one.
  const holdsEnd = (a: Item, area: Unit): boolean =>
    [endOn(a.from, all), endOn(a.to, all)].some((end) => end !== undefined && (end.id === area.id || inside(end.box, area.box)));
  let closePairs = 0;
  let closePx = 0;
  let wishPairs = 0;
  let beside = 0;
  let through = 0;
  let avoidable = 0;
  let nearWords = 0;
  let wordsOff = 0;
  const worst = { close: "none", beside: "none", through: "none", words: "none" };
  let tight = Infinity;
  arrows.forEach((a, i) => {
    for (const b of arrows.slice(i + 1)) {
      const found = sideBySide(a, b, APART);
      if (found !== undefined && found.longest >= RUN) {
        closePairs += 1;
        closePx += found.total;
        if (found.closest < tight) {
          tight = found.closest;
          worst.close = `${label(a)} and ${label(b)}, ${Math.round(found.closest).toString()} px apart for ${Math.round(found.longest).toString()} px`;
        }
      }
      const wished = sideBySide(a, b, WISHED);
      if (wished !== undefined && wished.longest >= RUN) wishPairs += 1;
    }
    const ends = [endOn(a.from, all), endOn(a.to, all)];
    for (const thing of things) {
      if (ends.some((e) => e?.id === thing.id) || ends.some((e) => e !== undefined && inside(e.box, thing.box))) continue;
      if (crossesBox(a, grown(thing.box, -3))) continue;
      const near = stretches(a)
        .map((s) => nearBox(s, thing.box, BY_THING))
        .filter((n) => n !== undefined);
      const run = near.reduce((sum, n) => sum + n.run, 0);
      // The zone round a thing is a box, so its corners are further than the room kept: the
      // closest the line comes has to be inside it too.
      const closest = Math.min(...near.map((n) => n.gap));
      if (run > GRAZE && closest < BY_THING) {
        beside += 1;
        if (worst.beside === "none") worst.beside = `${label(a)} by ${nameOf(thing)}`;
      }
    }
    for (const area of areas) {
      if (!holdsEnd(a, area) && crossesBox(a, grown(area.box, -3))) {
        through += 1;
        if (wayRound(a, area.box)) {
          avoidable += 1;
          if (worst.through === "none") worst.through = `${label(a)} through ${nameOf(area)}`;
        }
      }
      if (ends.some((e) => e?.id === area.id)) continue;
      const edges: readonly Stretch[] = [
        [[area.box.x, area.box.y], [area.box.x + area.box.w, area.box.y]],
        [[area.box.x, area.box.y + area.box.h], [area.box.x + area.box.w, area.box.y + area.box.h]],
        [[area.box.x, area.box.y], [area.box.x, area.box.y + area.box.h]],
        [[area.box.x + area.box.w, area.box.y], [area.box.x + area.box.w, area.box.y + area.box.h]],
      ];
      const along = edges.flatMap((edge) => stretches(a).flatMap((s) => besideEach(edge, s) ?? [])).filter((f) => f.gap < BY_AREA);
      if (Math.max(0, ...along.map((f) => f.run)) >= RUN) {
        beside += 1;
        if (worst.beside === "none") worst.beside = `${label(a)} along ${nameOf(area)}`;
      }
    }
    for (const t of board.filter((w) => isWords(w) && w.containerId === a.id)) {
      const zone = grown(rect(t), AROUND_WORDS);
      const onOther = arrows.some((o) => o.id !== a.id && crossesBox(o, zone));
      const onThing = things.some((u) => overlaps(zone, u.box));
      if (onOther || onThing) {
        nearWords += 1;
        if (worst.words === "none") worst.words = `words of ${label(a)}`;
      }
      if (!crossesBox(a, grown(rect(t), 4)) && !segments(a).some(([p, q]) => inside({ x: Math.min(p[0], q[0]), y: Math.min(p[1], q[1]), w: Math.abs(q[0] - p[0]), h: Math.abs(q[1] - p[1]) }, grown(rect(t), 4)))) wordsOff += 1;
    }
  });
  return { arrows: arrows.length, closePairs, closePx, wishPairs, beside, through, avoidable, nearWords, wordsOff, worst };
};

const overlaps = (a: Rect, b: Rect): boolean => Math.min(a.x + a.w, b.x + b.w) - Math.max(a.x, b.x) > 0 && Math.min(a.y + a.h, b.y + b.h) - Math.max(a.y, b.y) > 0;
