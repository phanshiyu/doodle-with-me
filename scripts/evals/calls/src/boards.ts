// Small hand-made boards, for testing the scores themselves.

import type { Act, Board, Call, Item, Moment, Shown, Trace } from "./trace.ts";

const baseItem: Item = {
  id: "",
  type: "rectangle",
  x: 0,
  y: 0,
  width: 0,
  height: 0,
  text: "",
  containerId: undefined,
  boundTo: [],
  groups: [],
  from: undefined,
  to: undefined,
  startId: undefined,
  endId: undefined,
  points: [],
  filled: false,
  mine: true,
};

/** A box with its label. */
export const box = (id: string, label: string, x: number, y: number, width = 160, height = 80): Board => [
  { ...baseItem, id, x, y, width, height, boundTo: [`${id}-t`] },
  { ...baseItem, id: `${id}-t`, type: "text", text: label, containerId: id, x: x + 10, y: y + 30, width: width - 20, height: 20 },
];

/** An arrow with its ends at the given points. */
export const arrow = (id: string, from: readonly [number, number], to: readonly [number, number]): Item => ({
  ...baseItem,
  id,
  type: "arrow",
  x: from[0],
  y: from[1],
  width: Math.abs(to[0] - from[0]),
  height: Math.abs(to[1] - from[1]),
  from,
  to,
  points: [
    [0, 0],
    [to[0] - from[0], to[1] - from[1]],
  ],
});

/** The words of an arrow, drawn in the middle of it. */
export const label = (id: string, arrowId: string, said: string, x: number, y: number, width = 80, height = 20): Item => ({
  ...baseItem,
  id,
  type: "text",
  text: said,
  containerId: arrowId,
  x,
  y,
  width,
  height,
});

/** Words lying free on the board. */
export const words = (id: string, said: string, x: number, y: number, width = 120, height = 20): Item => ({
  ...baseItem,
  id,
  type: "text",
  text: said,
  x,
  y,
  width,
  height,
});

export const at = (t: number, board: Board, by = "drawn", changed: readonly string[] = []): Moment => ({ t, board, by, changed });

export const call = (name: string, args: Call["args"], start: number, result: Call["result"] = {}): Call => ({
  name,
  args,
  start,
  end: start + 100,
  result,
});

export const trace = (parts: Partial<Trace>): Trace => ({
  name: "made up",
  moments: [],
  calls: [],
  acts: [],
  voices: [],
  stops: [],
  statuses: [],
  joined: undefined,
  ready: undefined,
  end: 60_000,
  ...parts,
});

export const act = (a: Act): Act => a;

/** A status the page was told, when. */
export const shown = (t: number, state: string, detail = ""): Shown => ({ t, state, detail, times: 1 });

/** A shape the page builds out of plain ones, with words that may say something else. */
export const form = (id: string, kind: "database" | "storage" | "queue" | "cache", label: string, x: number, y: number, width = 200, height = 120): Board => {
  const g = [id];
  const base: Item = { ...base_(), id, x, y, width, height, groups: g, boundTo: [`${id}-label`] };
  const words: Item = { ...base_(), id: `${id}-label`, type: "text", text: label, containerId: id, x: x + 20, y: y + 50, width: width - 40, height: 25, groups: g };
  const part = (n: number, extra: Partial<Item>): Item => ({ ...base_(), id: `${id}~a${n.toString()}`, groups: g, ...extra });
  if (kind === "cache") {
    return [base, part(0, { x: x + 8, y, width: width - 8, height: height - 8 }), part(1, { x, y: y + 8, width: width - 8, height: height - 8 }), words];
  }
  if (kind === "queue") {
    const bar = (n: number, at: number): Item => part(n, { type: "line", x: x + width - at, y: y + 8, width: 0, height: height - 16, points: [[0, 0], [0, height - 16]] });
    return [
      base,
      part(0, { type: "line", x, y, width, height, points: [[0, 0], [width, height]] }),
      part(1, { type: "ellipse", x: x + width - 26, y, width: 26, height }),
      bar(2, 32),
      bar(3, 40),
      words,
    ];
  }
  // A database's bottom is as wide as its lid; a storage's is a tenth narrower at each side.
  const inset = kind === "storage" ? width * 0.1 : 0;
  return [
    base,
    part(0, { type: "line", x, y: y + 11, width, height: height - 11, points: [[0, 0], [inset, height - 22], [width - inset, height - 22], [width, 0]] }),
    part(1, { type: "ellipse", x, y, width, height: 22 }),
    words,
  ];
};

const base_ = (): Item => ({ ...baseItem });
