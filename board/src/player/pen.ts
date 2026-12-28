// How a thing looks part way through: shapes dragged out from a corner and then labelled, arrows
// and lines pulled from start to end, text typed, rings drawn round.
import type { Mark, Stroke } from "../protocol";

const DRAG_MS = 450;
const PAUSE_MS = 60;
const LETTER_MS = 40;

export type Point = [number, number];

export interface Pose {
  /** False before the pen touches the board. */
  visible: boolean;
  width: number;
  height: number;
  label: string;
  /** As much of an arrow, line, ring or path as is drawn. */
  points: Point[];
}

export const ease = (x: number): number => (x < 0.5 ? 4 * x ** 3 : 1 - (-2 * x + 2) ** 3 / 2);
const clamp = (x: number): number => Math.min(1, Math.max(0, x));

/** How far through a stroke the pen is, from 0 to 1. */
export const through = (stroke: Stroke, pen: number): number =>
  clamp((pen - stroke.start_ms) / Math.max(1, stroke.end_ms - stroke.start_ms));

const distance = ([ax, ay]: Point, [bx, by]: Point): number => Math.hypot(bx - ax, by - ay);

const lengthOf = (path: readonly Point[]): number =>
  path.reduce((sum, point, i) => sum + distance(path[i - 1] ?? point, point), 0);

/** The point `far` along the path. */
const along = (path: readonly Point[], far: number): Point => {
  let left = far;
  const origin: Point = [0, 0];
  let [from = origin] = path;
  for (const to of path.slice(1)) {
    const step = distance(from, to);
    if (step >= left && step > 0) {
      return [from[0] + ((to[0] - from[0]) * left) / step, from[1] + ((to[1] - from[1]) * left) / step];
    }
    left -= step;
    from = to;
  }
  return from;
};

/** The first part of the path, up to `share` of its length. */
export function cut(path: readonly Point[], share: number): Point[] {
  const [first] = path;
  if (first === undefined) return [];
  if (share >= 1) return [...path];
  const far = lengthOf(path) * share;
  const kept: Point[] = [first];
  let gone = 0;
  for (let i = 1; i < path.length; i++) {
    const point = path[i] ?? first;
    gone += distance(path[i - 1] ?? first, point);
    if (gone >= far) break;
    kept.push(point);
  }
  kept.push(along(path, far));
  return kept;
}

/** The same path as `count` points spread evenly along it, to glide between two paths. */
export function spread(path: readonly Point[], count: number): Point[] {
  const total = lengthOf(path);
  return Array.from({ length: count }, (_, i) => along(path, (total * i) / Math.max(1, count - 1)));
}

const RING_POINTS = 48;

/** A ring as a hand draws it: round once from the top, and a little over. */
export function ringPoints(width: number, height: number): Point[] {
  return Array.from({ length: RING_POINTS }, (_, i) => {
    const angle = -Math.PI / 2 + (i / (RING_POINTS - 1)) * Math.PI * 2.1;
    const out = 1 + (0.04 * i) / RING_POINTS;
    const at: Point = [width / 2 + (width / 2) * out * Math.cos(angle), height / 2 + (height / 2) * out * Math.sin(angle)];
    return at;
  });
}

/** The way a mark's line goes, from its `x` and `y`. */
export const pathOf = (mark: Mark): Point[] =>
  // A ring with points of its own is a line drawn over an arrow to point it out.
  mark.kind === "ring" && (mark.points ?? []).length === 0 ? ringPoints(mark.width, mark.height) : (mark.points ?? []);

/** The mark as far as it is drawn, `share` of the way through its stroke. */
export function partly(mark: Mark, share: number): Omit<Pose, "visible"> {
  const letters = Array.from(mark.label);
  const typing = letters.length === 0 ? 0 : PAUSE_MS + LETTER_MS * letters.length;
  const boxed = mark.kind === "box" || mark.kind === "circle" || mark.kind === "diamond";
  const joined = mark.kind === "arrow" || mark.kind === "line";
  // How much of the time goes on the shape before its words are written.
  const drawing = mark.kind === "text" ? 0 : boxed || joined ? DRAG_MS / (DRAG_MS + typing) : 1;
  const grown = boxed ? ease(clamp(share / drawing)) : clamp(share / Math.max(0.01, drawing));
  const pause = typing === 0 || mark.kind === "text" ? 0 : ((1 - drawing) * PAUSE_MS) / typing;
  const written = clamp((share - drawing - pause) / Math.max(0.01, 1 - drawing - pause));
  return {
    width: Math.max(4, mark.width * (boxed ? grown : 1)),
    height: Math.max(4, mark.height * (boxed ? grown : 1)),
    label: letters.slice(0, Math.floor(written * letters.length)).join(""),
    points: cut(pathOf(mark), ease(grown)),
  };
}

export function poseAt(stroke: Stroke & { act: "draw" }, pen: number): Pose {
  return { visible: pen >= stroke.start_ms && pen > 0, ...partly(stroke.mark, through(stroke, pen)) };
}
