#!/usr/bin/env node
// A stand-in for doodle-speech. The app starts it with the socket's path. It hears nothing: the
// person's lines come from the test over a second socket (`DWM_CONTROL`), and Claude's voice is
// silence of about the right length, ready after the time a real voice takes.
//
// From the test: {cmd: "talking" | "quiet" | "unclear"} and {cmd: "heard", text, sure, settled}.
// To the test: {ev: "speak" | "cancel" | "taken" | "voice", ...} with `at`, the clock in ms.

import { Buffer } from "node:buffer";
import { connect } from "node:net";
import process from "node:process";

import { encode, MESSAGE, MICROPHONE, reader, VOICE } from "./frames.ts";
import { field, num, obj, parse, text } from "./json.ts";

/** How long each word of Claude's voice lasts. */
const WORD_MS = 380;
/** What a real voice takes to get a sentence ready, from the start, and for each word. */
const READY_MS = 1_200;
const READY_PER_WORD_MS = 100;
const RATE = 24_000;
const CHUNK = 32_768;

const [, , socketPath] = process.argv;
const controlPath = process.env["DWM_CONTROL"];
if (socketPath === undefined || controlPath === undefined) process.exit(2);

const app = connect(socketPath);
const control = connect(controlPath);
let micSamples = 0;
let talkingFrom = 0;
let cancelled = -1;
/** When the voice is free for the next sentence. */
let freeAt = 0;

const toApp = (message: Readonly<Record<string, unknown>>): void => {
  app.write(encode(MESSAGE, Buffer.from(JSON.stringify(message))));
};
const toTest = (message: Readonly<Record<string, unknown>>): void => {
  control.write(`${JSON.stringify({ ...message, at: Date.now() })}\n`);
};
const ms = (): number => Math.floor(micSamples / 16);

const voice = (sentence: number, words: readonly string[]): void => {
  const each = words.map((word, i) => ({ text: word, start_ms: 100 + i * WORD_MS, end_ms: 100 + (i + 1) * WORD_MS }));
  const length = 100 + words.length * WORD_MS + 100;
  toApp({ type: "voice", sentence, rate: RATE, words: each, length_ms: length });
  const head = Buffer.alloc(8);
  head.writeBigUInt64LE(BigInt(sentence));
  const sound = Buffer.alloc((RATE / 1000) * length * 2);
  for (let at = 0; at < sound.length; at += CHUNK) {
    app.write(encode(VOICE, Buffer.concat([head, sound.subarray(at, at + CHUNK)])));
  }
  toApp({ type: "voice_done", sentence });
  toTest({ ev: "voice", sentence, length_ms: length });
};

const speak = (sentence: number, said: string): void => {
  const words = said.split(/\s+/u).filter((word) => word !== "");
  const now = Date.now();
  freeAt = Math.max(now, freeAt) + READY_MS + READY_PER_WORD_MS * words.length;
  setTimeout(() => {
    if (sentence > cancelled) voice(sentence, words);
  }, freeAt - now);
};

app.on(
  "data",
  reader((frame) => {
    if (frame.kind === MICROPHONE) {
      micSamples += frame.payload.length / 2;
    } else if (frame.kind === MESSAGE) {
      const message = parse(frame.payload.toString("utf8"));
      const kind = text(field(message, "type"));
      const sentence = num(field(message, "sentence"));
      if (kind === "speak") {
        toTest({ ev: "speak", sentence, text: text(field(message, "text")) });
        speak(sentence, text(field(message, "text")));
      } else if (kind === "cancel") {
        cancelled = Math.max(cancelled, sentence);
        freeAt = Date.now();
        toTest({ ev: "cancel", sentence });
        toApp({ type: "cancelled", sentence });
      } else {
        toTest({ ev: kind });
      }
    }
  }),
);

let commands = "";
control.on("data", (chunk) => {
  commands += chunk.toString("utf8");
  for (let end = commands.indexOf("\n"); end >= 0; end = commands.indexOf("\n")) {
    const command = obj(parse(commands.slice(0, end)));
    commands = commands.slice(end + 1);
    const kind = text(command["cmd"]);
    if (kind === "talking") {
      talkingFrom = ms();
      toApp({ type: "talking", at_ms: talkingFrom });
    } else if (kind === "quiet") {
      toApp({ type: "quiet", at_ms: ms() });
    } else if (kind === "unclear") {
      toApp({ type: "unclear", until_ms: ms() });
    } else if (kind === "heard") {
      toApp({
        type: "heard",
        from_ms: talkingFrom,
        until_ms: ms(),
        text: text(command["text"]),
        sure: command["sure"] !== false,
        settled: command["settled"] === true,
      });
    }
  }
});

// A real speech process takes a while to load its models: a test may ask for that.
const loadingMs = Number(process.env["DWM_READY_MS"] ?? "0");

app.on("connect", () => {
  setTimeout(() => {
    toApp({ type: "ready", ears: "script", words: "script", voice: "script" });
    toTest({ ev: "ready" });
  }, loadingMs);
});
app.on("close", () => process.exit(0));
app.on("error", () => process.exit(0));
control.on("error", () => process.exit(0));
