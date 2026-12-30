// Small hand-made boards, for testing the scores themselves.

import type { Act, Board, Call, Item, Moment, Trace } from "./trace.ts";

const base: Item = {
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
  { ...base, id, x, y, width, height, boundTo: [`${id}-t`] },
  { ...base, id: `${id}-t`, type: "text", text: label, containerId: id, x: x + 10, y: y + 30, width: width - 20, height: 20 },
];

/** An arrow with its ends at the given points. */
export const arrow = (id: string, from: readonly [number, number], to: readonly [number, number]): Item => ({
  ...base,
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
  ...base,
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
  ...base,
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
  end: 60_000,
  ...parts,
});

export const act = (a: Act): Act => a;
