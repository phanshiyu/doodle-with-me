// The messages between the app and the page, as docs/slice-1.md and docs/slice-2.md fix them.

/** The most one message to the app may hold. The other limits follow from it, as in the app. */
export const MOST_MESSAGE = 4 * 1024 * 1024;
/** The most the pictures of one answer may take together, in base64 characters. */
export const MOST_PICTURES = MOST_MESSAGE / 2;
/** The longest data URL of a pasted image. */
export const MOST_IMAGE = (MOST_MESSAGE / 4) * 3;

export type Colour = "blue" | "green" | "yellow" | "red" | "plain";
export type CallState = "waiting" | "open" | "ended";
export type Who = "you" | "agent";

export interface Word {
  text: string;
  start_ms: number;
  end_ms: number;
}

export type Kind = "box" | "circle" | "diamond" | "text" | "arrow" | "line" | "ring" | "path";

/** A shape the page builds out of several plain ones, which move as one. */
export type Form =
  | "database"
  | "queue"
  | "cache"
  | "storage"
  | "cloud"
  | "person"
  | "phone"
  | "browser"
  | "pill"
  | "start"
  | "end"
  | "cell";

/** What an end of an arrow looks like. */
export type Head = "none" | "arrow" | "dot" | "bar" | "one" | "one_or_many" | "many";

/** Something of the agent's on the board. */
export interface Mark {
  shape: string;
  kind: Kind;
  x: number;
  y: number;
  width: number;
  height: number;
  /** The words in a shape or on an arrow, or the text itself. May be empty. */
  label: string;
  colour: Colour;
  /** The label sits at the top, because other things are inside. */
  titled?: boolean;
  /** The way an arrow, line or path goes, from `x` and `y`. */
  points?: [number, number][];
  /** What an arrow or line is tied to at each end. */
  from?: string;
  to?: string;
  form?: Form;
  /** Lines under the title, as a table's columns. */
  rows?: string[];
  dashed?: boolean;
  /** How an arrow starts and ends, when not the usual. */
  tail?: Head;
  head?: Head;
  /** The size of its words, when not the usual. */
  font?: number;
  /** How many it stands for, a number or `N`: drawn as a stack with the count on it. */
  count?: string;
  /** Marks drawn and moved with it, each named `shape~number`. */
  with?: Mark[];
  /** The person put it where it is: its place is theirs, what is written on it is still the agent's. */
  placed?: boolean;
}

interface Timed {
  start_ms: number;
  end_ms: number;
}

/** What becomes of one of the person's shapes. What is left out stays as it is. */
export interface Change {
  id: string;
  /** Its new `x` and `y`. */
  at?: [number, number];
  /** Its new width and height. */
  size?: [number, number];
  colour?: Colour;
  /** New words, on it or in it. */
  text?: string;
  /** The way an arrow goes now, from its new `x` and `y`. */
  points?: [number, number][];
  /** What a loose arrow is now tied to at its start and end. */
  ends?: [string, string];
  erase?: boolean;
}

export interface Stepped {
  step: string;
  back: boolean;
}

/** One thing the pen does, timed from the start of its sentence's sound. */
export type Stroke = Timed &
  (
    | { act: "draw"; mark: Mark }
    | { act: "move"; shape: string; mark: Mark; also: Mark[] }
    | { act: "erase"; shape: string; targets: string[] }
    // Changes to the person's things, which they asked for: one step to undo.
    | { act: "adjust"; shape: string; changes: Change[]; also: Mark[] }
  );

/** What a stroke is called in `finished`. */
export const strokeId = (stroke: Stroke): string => (stroke.act === "draw" ? stroke.mark.shape : stroke.shape);

/** An Excalidraw element as it travels. The canvas checks the rest of its fields. */
export interface WireElement {
  readonly id: string;
  readonly type: string;
  readonly version: number;
  readonly [field: string]: unknown;
}

/** The kind of thing the agent is busy with. Only ever the kind. */
export type Activity = "reading" | "searching" | "running" | "thinking" | "drawing";

/** What the call is still waiting for before it can listen. */
export type Need = "microphone" | "speech" | "agent";

/** Whose turn it is, as the app decides it. What only the page knows it says itself. */
export type Status =
  | { state: "getting_ready"; waiting_for: Need }
  | { state: "go_ahead" }
  | { state: "hearing" }
  | { state: "working"; what: Activity }
  | { state: "talking" }
  | { state: "cant_hear"; why: "speech_gone" | "silent" }
  | { state: "muted" };

export type ToPage =
  // `skipped` counts shapes that could not be read. It is not part of what the app sends.
  | { type: "board"; shapes: (WireElement | Mark)[]; skipped?: number }
  | { type: "call"; state: CallState }
  | { type: "say"; sentence: number; text: string; rate: number; words: Word[]; length_ms: number; strokes: Stroke[]; kept?: boolean }
  | { type: "say_done"; sentence: number }
  | { type: "duck"; sentence: number }
  | { type: "resume"; sentence: number }
  | { type: "stop"; sentence: number; kept?: boolean }
  | { type: "caption"; who: Who; text: string }
  // `times`: how often this state has been shown in this call.
  | { type: "status"; status: Status; times: number }
  | { type: "look"; id: number; parts?: string[][] }
  | { type: "image"; id: string; data: string };

export type ToApp =
  | { type: "join" }
  | { type: "mute"; on: boolean }
  | { type: "hang_up" }
  // `ms` of sound louder than the page's mark for talking, since the last one of these.
  | { type: "loud"; ms: number }
  | { type: "progress"; sentence: number; played_ms: number; finished: string[] }
  | { type: "played"; sentence: number }
  | { type: "stopped"; sentence: number; played_ms: number; finished: string[] }
  | { type: "shapes"; changed: WireElement[]; removed: string[] }
  // `left`: shapes a change left alone, because the person had hold of them.
  // `stepped`: changes the person has undone (`back`) or done again.
  | { type: "drawn"; changed: WireElement[]; removed: string[]; left?: string[]; stepped?: Stepped[] }
  | { type: "view"; x: number; y: number; width: number; height: number }
  | { type: "picture"; id: number; pngs: string[] }
  | { type: "image"; id: string; data: string }
  // A pasted image too large to send even made smaller: the app has no file for it.
  | { type: "image_lost"; id: string };
