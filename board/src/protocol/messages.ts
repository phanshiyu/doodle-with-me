// The messages between the app and the page, as docs/slice-1.md fixes them.

export type Colour = "blue" | "green" | "yellow" | "red" | "plain";
export type CallState = "waiting" | "open" | "ended";
export type Who = "you" | "agent";

export interface Word {
  text: string;
  start_ms: number;
  end_ms: number;
}

/** A box on the board. */
export interface Box {
  shape: string;
  kind: "box";
  x: number;
  y: number;
  width: number;
  height: number;
  label: string;
  colour: Colour;
}

/** A box to be drawn, timed from the start of its sentence's sound. */
export interface Stroke extends Box {
  start_ms: number;
  end_ms: number;
}

/** An Excalidraw element as it travels. The canvas checks the rest of its fields. */
export interface WireElement {
  readonly id: string;
  readonly type: string;
  readonly version: number;
  readonly [field: string]: unknown;
}

export type ToPage =
  // `skipped` counts shapes that could not be read. It is not part of what the app sends.
  | { type: "board"; shapes: (WireElement | Box)[]; skipped?: number }
  | { type: "call"; state: CallState }
  | { type: "say"; sentence: number; rate: number; words: Word[]; length_ms: number; strokes: Stroke[] }
  | { type: "say_done"; sentence: number }
  | { type: "duck"; sentence: number }
  | { type: "resume"; sentence: number }
  | { type: "stop"; sentence: number }
  | { type: "caption"; who: Who; text: string };

export type ToApp =
  | { type: "join" }
  | { type: "mute"; on: boolean }
  | { type: "hang_up" }
  | { type: "progress"; sentence: number; played_ms: number; finished: string[] }
  | { type: "played"; sentence: number }
  | { type: "stopped"; sentence: number; played_ms: number; finished: string[] }
  | { type: "shapes"; changed: WireElement[]; removed: string[] };
