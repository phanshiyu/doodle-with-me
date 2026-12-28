import { describe, expect, test } from "vitest";

import { decodeVoice, encodeMicrophone } from "./binary";
import examples from "./examples.json";
import { parseToApp, parseToPage } from "./parse";

describe("the examples the app tests against", () => {
  test.each(examples.to_page)("to page: $type", (message) => {
    expect(parseToPage(message)).toEqual(message);
  });
  test.each(examples.to_app)("to app: $type", (message) => {
    expect(parseToApp(message)).toEqual(message);
  });
  test("there is one of every message", () => {
    expect(new Set(examples.to_page.map((m) => m.type)).size).toBe(11);
    expect(new Set(examples.to_app.map((m) => m.type)).size).toBe(11);
  });
});

describe("what gets refused", () => {
  test.each([
    null,
    [],
    "stop",
    { type: "nope" },
    { type: "stop" },
    { type: "stop", sentence: -1 },
    { type: "stop", sentence: 1.5 },
    { type: "caption", who: "them", text: "" },
    { type: "call", state: "busy" },
    { type: "board", shapes: "all of them" },
    { type: "say", sentence: 1, text: "", rate: 24_000, words: [], length_ms: Number.NaN, strokes: [] },
    { type: "say", sentence: 1, text: "", words: [], length_ms: 1, strokes: [] },
    { type: "say", sentence: 1, text: "", rate: 7_999, words: [], length_ms: 1, strokes: [] },
    { type: "say", sentence: 1, text: "", rate: 48_001, words: [], length_ms: 1, strokes: [] },
    { type: "say", sentence: 1, text: "", rate: 24_000, words: [], length_ms: 1, strokes: [{ kind: "box" }] },
  ])("%j", (message) => {
    expect(parseToPage(message)).toBeUndefined();
  });
});

test("one bad shape is left out, not the board", () => {
  const good = { id: "a", type: "ellipse", version: 1 };
  expect(parseToPage({ type: "board", shapes: [{ type: "rectangle" }, good, 7, { shape: "s", kind: "box" }] })).toEqual({
    type: "board",
    shapes: [good],
    skipped: 3,
  });
});

describe("binary sound", () => {
  test("microphone frames are one kind byte and little endian samples", () => {
    expect([...new Uint8Array(encodeMicrophone(Int16Array.of(1, -2)))]).toEqual([1, 1, 0, 254, 255]);
  });
  test("voice frames carry their sentence", () => {
    const frame = Uint8Array.of(2, 7, 0, 0, 0, 0, 0, 0, 0, 1, 0, 254, 255).buffer;
    expect(decodeVoice(frame)).toEqual({ sentence: 7, samples: Int16Array.of(1, -2) });
  });
  test("broken voice frames are refused", () => {
    expect(decodeVoice(Uint8Array.of(2, 0).buffer)).toBeUndefined();
    expect(decodeVoice(new Uint8Array(10).fill(2).buffer)).toBeUndefined();
    expect(decodeVoice(new Uint8Array(9).fill(1).buffer)).toBeUndefined();
  });
});
