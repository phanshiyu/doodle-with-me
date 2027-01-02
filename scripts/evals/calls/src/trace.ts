// What a run records: everything with the time it happened, in ms from the start of the call.

import type { Obj } from "./json.ts";

/** One thing of the board as the page really has it (an Excalidraw element, read). */
export interface Item {
  readonly id: string;
  readonly type: string;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  readonly height: number;
  /** The words of a text, or the label that sits in a shape. */
  readonly text: string;
  readonly containerId: string | undefined;
  readonly boundTo: readonly string[];
  /** Things that move as one share a group. */
  readonly groups: readonly string[];
  /** For an arrow: where it starts and ends, in board coordinates. */
  readonly from: readonly [number, number] | undefined;
  readonly to: readonly [number, number] | undefined;
  readonly startId: string | undefined;
  readonly endId: string | undefined;
  readonly points: readonly (readonly [number, number])[];
  /** It has a background, so what is under it is hidden, not held. */
  readonly filled: boolean;
  /** Whether the agent drew it. A shape the person made, or moved by hand, is theirs. */
  readonly mine: boolean;
}

export type Board = readonly Item[];

export interface Call {
  readonly name: string;
  readonly args: Obj;
  readonly start: number;
  readonly end: number;
  readonly result: Obj;
}

/** A person's act, as it should be read by the scorer. */
export interface Act {
  readonly t: number;
  readonly kind: "ask" | "agree" | "talk" | "noise" | "drag" | "resize" | "undo" | "delete" | "stop" | "settled";
  /** What was said, or on what. */
  readonly what: string;
  /** For something asked for or agreed to: the label of the thing, so that it can be looked for. */
  readonly wants?: string;
  /** The ids of the things the act touched. */
  readonly ids?: readonly string[];
  /** The person is waiting to be answered. */
  readonly answer?: boolean;
}

export interface Moment {
  readonly t: number;
  readonly board: Board;
  /** `shapes` when the page tells of the person's changes, `drawn` of the agent's. */
  readonly by: string;
  readonly changed: readonly string[];
}

/** One status the call bar was told to show, with the time the page got it. */
export interface Shown {
  readonly t: number;
  readonly state: string;
  /** What the agent does, when the state is `working`; what it waits for, when `getting_ready`. */
  readonly detail: string;
  readonly times: number;
}

export interface Trace {
  readonly name: string;
  /** The board after every change the page made, with its time. */
  readonly moments: readonly Moment[];
  readonly calls: readonly Call[];
  readonly acts: readonly Act[];
  /** Each sentence the agent said: when it was handed over, when its first sound was sent, and the words. */
  readonly voices: readonly { readonly spoken: number; readonly t: number; readonly text: string; readonly sentence: number }[];
  /** When the app told the page to stop, and which sentence. */
  readonly stops: readonly { readonly t: number; readonly sentence: number }[];
  /** Every status the page was told, in order. */
  readonly statuses: readonly Shown[];
  /** When the page sent `join`, and when speech said it was ready. */
  readonly joined: number | undefined;
  readonly ready: number | undefined;
  readonly end: number;
}
