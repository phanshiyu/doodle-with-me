import { MAX_RATE, MIN_RATE } from "./binary";
import type { Change, Mark, Status, Stepped, Stroke, ToApp, ToPage, WireElement, Word } from "./messages";

type Fields = Readonly<Record<string, unknown>>;
type Read<T> = (value: unknown) => T;

class Invalid extends Error {}

const fail = (what: string): never => {
  throw new Invalid(what);
};

const isFields = (value: unknown): value is Fields =>
  typeof value === "object" && value !== null && !Array.isArray(value);
const fields: Read<Fields> = (value) => (isFields(value) ? value : fail("object"));
const text: Read<string> = (value) => (typeof value === "string" ? value : fail("string"));
const flag: Read<boolean> = (value) => (typeof value === "boolean" ? value : fail("boolean"));
const number: Read<number> = (value) =>
  typeof value === "number" && Number.isFinite(value) ? value : fail("number");
const count: Read<number> = (value) => {
  const n = number(value);
  return Number.isSafeInteger(n) && n >= 0 ? n : fail("count");
};
const size: Read<number> = (value) => {
  const n = number(value);
  return n >= 0 ? n : fail("size");
};
const rate: Read<number> = (value) => {
  const n = count(value);
  return n >= MIN_RATE && n <= MAX_RATE ? n : fail("rate");
};
const list =
  <T>(read: Read<T>): Read<T[]> =>
  (value) =>
    Array.isArray(value) ? value.map((item: unknown) => read(item)) : fail("list");
const oneOf =
  <T extends string>(...allowed: readonly T[]): Read<T> =>
  (value) =>
    allowed.find((item) => item === value) ?? fail("choice");

const word: Read<Word> = (value) => {
  const f = fields(value);
  return { text: text(f["text"]), start_ms: size(f["start_ms"]), end_ms: size(f["end_ms"]) };
};

const colour = oneOf("blue", "green", "yellow", "red", "plain");
const pair: Read<[number, number]> = (value) =>
  Array.isArray(value) && value.length === 2 ? [number(value[0]), number(value[1])] : fail("pair");

const form = oneOf(
  "database",
  "queue",
  "cache",
  "storage",
  "cloud",
  "person",
  "phone",
  "browser",
  "pill",
  "start",
  "end",
  "cell",
);
const head = oneOf("none", "arrow", "dot", "bar", "one", "one_or_many", "many");

/** `deep`: a mark drawn with another has none of its own. */
const markAt = (value: unknown, deep: number): Mark => {
  const f = fields(value);
  return {
    shape: text(f["shape"]),
    kind: oneOf("box", "circle", "diamond", "text", "arrow", "line", "ring", "path")(f["kind"]),
    x: number(f["x"]),
    y: number(f["y"]),
    width: size(f["width"]),
    height: size(f["height"]),
    label: text(f["label"]),
    colour: colour(f["colour"]),
    ...(f["titled"] === undefined ? {} : { titled: flag(f["titled"]) }),
    ...(f["points"] === undefined ? {} : { points: list(pair)(f["points"]) }),
    ...(f["from"] === undefined ? {} : { from: text(f["from"]) }),
    ...(f["to"] === undefined ? {} : { to: text(f["to"]) }),
    ...(f["form"] === undefined ? {} : { form: form(f["form"]) }),
    ...(f["rows"] === undefined ? {} : { rows: list(text)(f["rows"]) }),
    ...(f["dashed"] === undefined ? {} : { dashed: flag(f["dashed"]) }),
    ...(f["tail"] === undefined ? {} : { tail: head(f["tail"]) }),
    ...(f["head"] === undefined ? {} : { head: head(f["head"]) }),
    ...(f["font"] === undefined ? {} : { font: size(f["font"]) }),
    ...(f["count"] === undefined ? {} : { count: text(f["count"]) }),
    ...(f["placed"] === undefined ? {} : { placed: flag(f["placed"]) }),
    ...(f["with"] === undefined
      ? {}
      : { with: deep > 0 ? fail("nested") : list((item) => markAt(item, deep + 1))(f["with"]) }),
  };
};
const mark: Read<Mark> = (value) => markAt(value, 0);

const change: Read<Change> = (value) => {
  const f = fields(value);
  return {
    id: text(f["id"]),
    ...(f["at"] === undefined ? {} : { at: pair(f["at"]) }),
    ...(f["size"] === undefined ? {} : { size: pair(f["size"]) }),
    ...(f["colour"] === undefined ? {} : { colour: colour(f["colour"]) }),
    ...(f["text"] === undefined ? {} : { text: text(f["text"]) }),
    ...(f["points"] === undefined ? {} : { points: list(pair)(f["points"]) }),
    ...(f["ends"] === undefined ? {} : { ends: ends(f["ends"]) }),
    ...(f["erase"] === undefined ? {} : { erase: flag(f["erase"]) }),
  };
};
const ends: Read<[string, string]> = (value) => {
  const [from, to, ...more] = list(text)(value);
  return from === undefined || to === undefined || more.length > 0 ? fail("two ends") : [from, to];
};

const stepped: Read<Stepped> = (value) => {
  const f = fields(value);
  return { step: text(f["step"]), back: flag(f["back"]) };
};

const stroke: Read<Stroke> = (value) => {
  const f = fields(value);
  const timed = { start_ms: size(f["start_ms"]), end_ms: size(f["end_ms"]) };
  const act = oneOf("draw", "move", "erase", "adjust")(f["act"]);
  switch (act) {
    case "draw":
      return { act, mark: mark(f["mark"]), ...timed };
    case "move":
      return { act, shape: text(f["shape"]), mark: mark(f["mark"]), also: list(mark)(f["also"]), ...timed };
    case "erase":
      return { act, shape: text(f["shape"]), targets: list(text)(f["targets"]), ...timed };
    case "adjust":
      return { act, shape: text(f["shape"]), changes: list(change)(f["changes"]), also: list(mark)(f["also"]), ...timed };
  }
};

const element: Read<WireElement> = (value) => {
  const f = fields(value);
  return { ...f, id: text(f["id"]), type: text(f["type"]), version: count(f["version"]) };
};

const shape: Read<WireElement | Mark> = (value) =>
  "kind" in fields(value) ? mark(value) : element(value);

const attempt = <T>(read: Read<T>, value: unknown): T | undefined => {
  try {
    return read(value);
  } catch (error) {
    if (error instanceof Invalid) return undefined;
    throw error;
  }
};

/** One bad shape must not cost the whole board. */
const board = (value: unknown): Extract<ToPage, { type: "board" }> => {
  if (!Array.isArray(value)) return fail("list");
  const shapes = value.flatMap((item: unknown) => attempt(shape, item) ?? []);
  const skipped = value.length - shapes.length;
  return { type: "board", shapes, ...(skipped > 0 ? { skipped } : {}) };
};

const activity = oneOf("reading", "searching", "running", "thinking", "drawing");

const status: Read<Status> = (value) => {
  const f = fields(value);
  const state = oneOf("getting_ready", "go_ahead", "hearing", "working", "talking", "cant_hear", "muted")(f["state"]);
  switch (state) {
    case "getting_ready":
      return { state, waiting_for: oneOf("microphone", "speech", "agent")(f["waiting_for"]) };
    case "working":
      return { state, what: activity(f["what"]) };
    case "cant_hear":
      return { state, why: oneOf("speech_gone", "silent")(f["why"]) };
    case "go_ahead":
    case "hearing":
    case "talking":
    case "muted":
      return { state };
  }
};

const toPage: Read<ToPage> = (value) => {
  const f = fields(value);
  const type = oneOf<ToPage["type"]>(
    "board",
    "call",
    "say",
    "say_done",
    "duck",
    "resume",
    "stop",
    "caption",
    "status",
    "look",
    "image",
  )(f["type"]);
  switch (type) {
    case "board":
      return board(f["shapes"]);
    case "call":
      return { type, state: oneOf("waiting", "open", "ended")(f["state"]) };
    case "say":
      return {
        type,
        sentence: count(f["sentence"]),
        text: text(f["text"]),
        rate: rate(f["rate"]),
        words: list(word)(f["words"]),
        length_ms: size(f["length_ms"]),
        strokes: list(stroke)(f["strokes"]),
        ...(f["kept"] === undefined ? {} : { kept: flag(f["kept"]) }),
      };
    case "say_done":
    case "duck":
    case "resume":
      return { type, sentence: count(f["sentence"]) };
    case "stop":
      return { type, sentence: count(f["sentence"]), ...(f["kept"] === undefined ? {} : { kept: flag(f["kept"]) }) };
    case "caption":
      return { type, who: oneOf("you", "agent")(f["who"]), text: text(f["text"]) };
    case "status":
      return { type, status: status(f["status"]), times: count(f["times"]) };
    case "look":
      return { type, id: count(f["id"]), ...(f["parts"] === undefined ? {} : { parts: list(list(text))(f["parts"]) }) };
    case "image":
      return { type, id: text(f["id"]), data: text(f["data"]) };
  }
};

const toApp: Read<ToApp> = (value) => {
  const f = fields(value);
  const type = oneOf<ToApp["type"]>(
    "join",
    "mute",
    "hang_up",
    "loud",
    "progress",
    "played",
    "stopped",
    "shapes",
    "drawn",
    "view",
    "picture",
    "image",
    "image_lost",
  )(f["type"]);
  switch (type) {
    case "join":
    case "hang_up":
      return { type };
    case "mute":
      return { type, on: flag(f["on"]) };
    case "loud":
      return { type, ms: size(f["ms"]) };
    case "progress":
    case "stopped":
      return {
        type,
        sentence: count(f["sentence"]),
        played_ms: size(f["played_ms"]),
        finished: list(text)(f["finished"]),
      };
    case "played":
      return { type, sentence: count(f["sentence"]) };
    case "shapes":
    case "drawn":
      return {
        type,
        changed: list(element)(f["changed"]),
        removed: list(text)(f["removed"]),
        ...(type === "drawn" && f["left"] !== undefined ? { left: list(text)(f["left"]) } : {}),
        ...(type === "drawn" && f["stepped"] !== undefined ? { stepped: list(stepped)(f["stepped"]) } : {}),
      };
    case "view":
      return { type, x: number(f["x"]), y: number(f["y"]), width: size(f["width"]), height: size(f["height"]) };
    case "picture":
      return { type, id: count(f["id"]), pngs: list(text)(f["pngs"]) };
    case "image":
      return { type, id: text(f["id"]), data: text(f["data"]) };
    case "image_lost":
      return { type, id: text(f["id"]) };
  }
};

/** The message in `value`, or undefined if it isn't one. */
export const parseToPage = (value: unknown): ToPage | undefined => attempt(toPage, value);
export const parseToApp = (value: unknown): ToApp | undefined => attempt(toApp, value);
