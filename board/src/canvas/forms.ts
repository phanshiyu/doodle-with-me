// The shapes Excalidraw doesn't have, built from plain ones inside the mark's own room. Each part is
// an ordinary element, grouped with the rest, so the person can move or change any of it.
import type { Point } from "../player/pen";
import type { Form } from "../protocol";

interface Room {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** One part of a form: a line through points (closed, it is filled), or a plain shape. */
export type Art =
  | { type: "line"; points: Point[]; filled: boolean; smooth: boolean }
  | { type: "ellipse" | "rectangle"; room: Room; filled: boolean; ink: boolean };

const line = (points: Point[], filled = false, smooth = false): Art => ({ type: "line", points, filled, smooth });
const oval = (x: number, y: number, width: number, height: number, filled = true, ink = false): Art => ({
  type: "ellipse",
  room: { x, y, width, height },
  filled,
  ink,
});

/** Points along part of an ellipse, the angle in turns. */
const arc = (cx: number, cy: number, rx: number, ry: number, from: number, to: number, steps = 10): Point[] =>
  Array.from({ length: steps + 1 }, (_, i): Point => {
    const angle = 2 * Math.PI * (from + ((to - from) * i) / steps);
    return [cx + rx * Math.cos(angle), cy + ry * Math.sin(angle)];
  });

/** How tall the lid of a cylinder is. */
export const LID = 22;

const database = ({ x, y, width, height }: Room): Art[] => {
  const [cx, rx, ry] = [x + width / 2, width / 2, LID / 2];
  const bottom = y + height - ry;
  const body: Point[] = [[x, y + ry], ...arc(cx, bottom, rx, ry, 0.5, 0), [x + width, y + ry]];
  return [line([...body, ...arc(cx, y + ry, rx, ry, 0, 0.5), [x, y + ry]], true), oval(x, y, width, LID)];
};

const queue = ({ x, y, width, height }: Room): Art[] => {
  const [rx, ry, cy] = [13, height / 2, y + height / 2];
  const body: Point[] = [...arc(x + rx, cy, rx, ry, 0.25, 0.75), ...arc(x + width - rx, cy, rx, ry, 0.75, 1.25), [x + rx, y + height]];
  return [
    line(body, true),
    oval(x + width - 2 * rx, y, 2 * rx, height),
    line([[x + width - 2 * rx - 16, y + 8], [x + width - 2 * rx - 16, y + height - 8]]),
    line([[x + width - 2 * rx - 30, y + 8], [x + width - 2 * rx - 30, y + height - 8]]),
  ];
};

const cache = ({ x, y, width, height }: Room): Art[] => [
  { type: "rectangle", room: { x: x + 8, y, width: width - 8, height: height - 8 }, filled: true, ink: false },
  { type: "rectangle", room: { x, y: y + 8, width: width - 8, height: height - 8 }, filled: true, ink: false },
];

const storage = ({ x, y, width, height }: Room): Art[] => {
  const [cx, inset, ry] = [x + width / 2, width * 0.1, LID / 2];
  const bottom = y + height - ry;
  const body: Point[] = [[x, y + ry], ...arc(cx, bottom, width / 2 - inset, ry, 0.5, 0), [x + width, y + ry]];
  return [line([...body, ...arc(cx, y + ry, width / 2, ry, 0, 0.5), [x, y + ry]], true), oval(x, y, width, LID)];
};

/** Bumps round an oval. */
const cloud = ({ x, y, width, height }: Room): Art[] => {
  const [cx, cy, rx, ry, bumps] = [x + width / 2, y + height / 2, width * 0.42, height * 0.36, 9];
  const points = Array.from({ length: bumps * 6 + 1 }, (_, i): Point => {
    const turn = i / (bumps * 6);
    const out = 1 + 0.2 * Math.abs(Math.sin(turn * bumps * Math.PI));
    return [cx + rx * out * Math.cos(2 * Math.PI * turn), cy + ry * out * Math.sin(2 * Math.PI * turn)];
  });
  const [first = [x, y]] = points;
  return [line([...points.slice(0, -1), first], true, true)];
};

const person = ({ x, y, width }: Room): Art[] => {
  const cx = x + width / 2;
  const shoulders = arc(cx, y + 66, 28, 36, 0.5, 1);
  return [oval(cx - 14, y + 2, 28, 28), line([...shoulders, [cx - 28, y + 66]], true)];
};

const phone = ({ x, y, width, height }: Room): Art[] => [
  line([[x + width / 2 - 20, y + 14], [x + width / 2 + 20, y + 14]]),
  line([[x + width / 2 - 24, y + height - 12], [x + width / 2 + 24, y + height - 12]]),
];

const browser = ({ x, y, width }: Room): Art[] => [
  line([[x, y + 30], [x + width, y + 30]]),
  ...[0, 1, 2].map((i) => oval(x + 10 + i * 16, y + 10, 10, 10, false)),
];

const pill = ({ x, y, width, height }: Room): Art[] => {
  const [ry, cy] = [height / 2, y + height / 2];
  const rx = Math.min(ry, width / 2);
  return [
    line(
      [...arc(x + rx, cy, rx, ry, 0.25, 0.75), ...arc(x + width - rx, cy, rx, ry, 0.75, 1.25), [x + rx, y + height]],
      true,
    ),
  ];
};

const end = ({ x, y, width, height }: Room): Art[] => [oval(x + 8, y + 8, width - 16, height - 16, true, true)];

/** How a form is made: whether the plain shape under it shows, and what goes on top. */
export interface Built {
  /** The base is only there for arrows and words to hold on to. */
  hidden: boolean;
  art: Art[];
}

export function build(form: Form, room: Room): Built {
  switch (form) {
    case "database":
      return { hidden: true, art: database(room) };
    case "queue":
      return { hidden: true, art: queue(room) };
    case "cache":
      return { hidden: true, art: cache(room) };
    case "storage":
      return { hidden: true, art: storage(room) };
    case "cloud":
      return { hidden: true, art: cloud(room) };
    case "person":
      return { hidden: true, art: person(room) };
    case "pill":
      return { hidden: true, art: pill(room) };
    case "phone":
      return { hidden: false, art: phone(room) };
    case "browser":
      return { hidden: false, art: browser(room) };
    case "end":
      return { hidden: false, art: end(room) };
    case "start":
    case "cell":
      return { hidden: false, art: [] };
  }
}
