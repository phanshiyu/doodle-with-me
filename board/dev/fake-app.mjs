// Plays the app's part for the page: serves the build under the app's content policy and speaks
// the protocol on /call. Run `npm run build`, then `node dev/fake-app.mjs` for a scripted call.
import { Buffer } from "node:buffer";
import { execFile } from "node:child_process";
import { log } from "node:console";
import { createHash } from "node:crypto";
import { mkdtemp, readFile, rm } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { extname, join, normalize, sep } from "node:path";
import { performance } from "node:perf_hooks";
import { argv } from "node:process";
import { setTimeout as sleep } from "node:timers/promises";
import { fileURLToPath } from "node:url";
import { promisify } from "node:util";

export const POLICY =
  "default-src 'self'; connect-src 'self'; media-src 'self' blob: mediastream:; " +
  "style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self' data:; " +
  "worker-src 'self' blob:; script-src 'self'";

const DIST = fileURLToPath(new URL("../dist", import.meta.url));
/** @type {Record<string, string>} */
const TYPES = {
  ".html": "text/html; charset=utf-8",
  ".js": "text/javascript",
  ".css": "text/css",
  ".json": "application/json",
  ".woff2": "font/woff2",
};

/**
 * A WebSocket frame from the server: unmasked and in one piece.
 * @param {number} opcode
 * @param {Buffer} payload
 */
const frame = (opcode, payload) => {
  const length = payload.length;
  const header = Buffer.alloc(length < 126 ? 2 : length < 65_536 ? 4 : 10);
  header[0] = 0x80 | opcode;
  if (length < 126) header[1] = length;
  else if (length < 65_536) {
    header[1] = 126;
    header.writeUInt16BE(length, 2);
  } else {
    header[1] = 127;
    header.writeBigUInt64BE(BigInt(length), 2);
  }
  return Buffer.concat([header, payload]);
};

/**
 * Reads the browser's frames out of the stream.
 * @param {(opcode: number, payload: Buffer) => void} take
 */
const reader = (take) => {
  let buffered = Buffer.alloc(0);
  let opcode = 0;
  /** @type {Buffer[]} */
  let parts = [];
  return (/** @type {Buffer} */ chunk) => {
    buffered = Buffer.concat([buffered, chunk]);
    for (;;) {
      if (buffered.length < 2) return;
      const first = buffered.readUInt8(0);
      const second = buffered.readUInt8(1);
      let length = second & 0x7f;
      let start = 2;
      if (length === 126) {
        if (buffered.length < 4) return;
        length = buffered.readUInt16BE(2);
        start = 4;
      } else if (length === 127) {
        if (buffered.length < 10) return;
        length = Number(buffered.readBigUInt64BE(2));
        start = 10;
      }
      // Browsers mask everything they send.
      const end = start + 4 + length;
      if (buffered.length < end) return;
      const mask = buffered.subarray(start, start + 4);
      const payload = Buffer.from(buffered.subarray(start + 4, end));
      for (let i = 0; i < payload.length; i++) payload.writeUInt8(payload.readUInt8(i) ^ mask.readUInt8(i % 4), i);
      buffered = buffered.subarray(end);
      if ((first & 0x0f) !== 0) opcode = first & 0x0f;
      parts.push(payload);
      if ((first & 0x80) === 0) continue;
      take(opcode, Buffer.concat(parts));
      parts = [];
    }
  };
};

/** @typedef {{ type: string, [field: string]: unknown }} Message */

/** @returns {Message} */
const asMessage = (/** @type {unknown} */ value) => {
  if (typeof value !== "object" || value === null || !("type" in value) || typeof value.type !== "string") {
    throw new Error("The page sent something that isn't a message.");
  }
  return { ...value, type: value.type };
};

/**
 * @param {object} [options]
 * @param {number} [options.port]
 */
export async function startFakeApp({ port = 0 } = {}) {
  /** @type {Message[]} */
  const messages = [];
  /** @type {{ bytes: number, kind: number, at: number }[]} */
  const sounds = [];
  /** @type {import("node:stream").Duplex | undefined} */
  let socket;
  let deaf = false;
  let closing = false;

  const server = createServer((request, response) => {
    const path = new URL(request.url ?? "/", "http://localhost").pathname;
    const file = normalize(join(DIST, path === "/" ? "index.html" : decodeURIComponent(path)));
    const missing = () => response.writeHead(404).end();
    if (!file.startsWith(DIST + sep)) return void missing();
    void readFile(file).then((body) => {
      response
        .writeHead(200, {
          "content-type": TYPES[extname(file)] ?? "application/octet-stream",
          "content-security-policy": POLICY,
        })
        .end(body);
    }, missing);
  });

  server.on("upgrade", (request, duplex) => {
    const key = request.headers["sec-websocket-key"];
    if (request.url !== "/call" || key === undefined) return void duplex.destroy();
    const accept = createHash("sha1").update(`${key}258EAFA5-E914-47DA-95CA-C5AB0DC85B11`).digest("base64");
    duplex.write(
      "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n" +
        `Sec-WebSocket-Accept: ${accept}\r\n\r\n`,
    );
    socket = duplex;
    closing = false;
    duplex.on(
      "data",
      reader((opcode, payload) => {
        if (opcode === 1 && !deaf) messages.push(asMessage(JSON.parse(payload.toString("utf8"))));
        else if (opcode === 2) sounds.push({ bytes: payload.length, kind: payload.readUInt8(0), at: performance.now() });
        // A close is answered once, and not at all when we began it.
        else if (opcode === 8) duplex.end(closing ? undefined : frame(8, payload));
      }),
    );
    duplex.on("error", () => duplex.destroy());
  });

  await new Promise((resolve) => {
    server.listen(port, "127.0.0.1", () => {
      resolve(undefined);
    });
  });
  const address = server.address();
  if (address === null || typeof address === "string") throw new Error("No port.");

  /** @param {object} message */
  const send = (message) => {
    socket?.write(frame(1, Buffer.from(JSON.stringify(message))));
  };

  /**
   * @param {number} sentence
   * @param {Int16Array} samples
   */
  const voice = (sentence, samples) => {
    const header = Buffer.alloc(9);
    header[0] = 2;
    header.writeBigUInt64LE(BigInt(sentence), 1);
    const body = Buffer.from(samples.buffer, samples.byteOffset, samples.byteLength);
    socket?.write(frame(2, Buffer.concat([header, body])));
  };

  return {
    url: `http://127.0.0.1:${String(address.port)}/`,
    messages,
    sounds,
    send,
    voice,
    /** While deaf, what the page sends is lost, as into a dying socket. */
    deafen: (/** @type {boolean} */ on) => {
      deaf = on;
    },
    /** Closes the line with a code of the app's own. */
    hangUp: (/** @type {number} */ code) => {
      closing = true;
      const payload = Buffer.alloc(2);
      payload.writeUInt16BE(code, 0);
      socket?.write(frame(8, payload));
    },
    /** Cuts the line, as a dying app would. */
    drop: () => {
      socket?.destroy();
    },
    close: async () => {
      socket?.destroy();
      server.closeAllConnections();
      await new Promise((resolve) => server.close(resolve));
    },
  };
}

/** @typedef {Awaited<ReturnType<typeof startFakeApp>>} FakeApp */

/** A plain tone, so no voice model is needed. */
export const tone = (/** @type {number} */ ms, rate = 24_000, hz = 330) =>
  Int16Array.from({ length: (ms * rate) / 1000 }, (_, i) => Math.round(8000 * Math.sin((2 * Math.PI * hz * i) / rate)));

/** The words made into sound by macOS. */
export async function spoken(/** @type {string} */ words, rate = 22_050) {
  const folder = await mkdtemp(join(tmpdir(), "doodle-say-"));
  try {
    const file = join(folder, "say.wav");
    await promisify(execFile)("say", ["-o", file, "--file-format=WAVE", `--data-format=LEI16@${String(rate)}`, words]);
    const wav = await readFile(file);
    const data = wav.indexOf("data") + 8;
    const samples = new Int16Array((wav.length - data) >> 1);
    for (let i = 0; i < samples.length; i++) samples[i] = wav.readInt16LE(data + i * 2);
    return { samples, rate };
  } finally {
    await rm(folder, { recursive: true, force: true });
  }
}

/**
 * @param {FakeApp} app
 * @param {number} sentence
 * @param {string} words
 * @param {object[]} strokes
 */
async function speak(app, sentence, words, strokes) {
  const { samples, rate } = await spoken(words);
  const length_ms = Math.round((samples.length * 1000) / rate);
  app.send({ type: "caption", who: "agent", text: words });
  app.send({ type: "say", sentence, rate, words: [], length_ms, strokes });
  app.voice(sentence, samples);
  app.send({ type: "say_done", sentence });
  return { samples, length_ms };
}

async function script(/** @type {FakeApp} */ app) {
  while (!app.messages.some((message) => message.type === "join")) await sleep(100);
  app.send({ type: "call", state: "open" });
  await sleep(800);
  const box = { kind: "box", width: 190, height: 92 };
  const first = await speak(app, 1, "So the A P I takes requests, and it hands each one to a queue.", [
    { act: "draw", mark: { ...box, shape: "s1", x: 300, y: 260, label: "API", colour: "blue" }, start_ms: 300, end_ms: 1800 },
  ]);
  await sleep(1500);
  app.send({ type: "duck", sentence: 1 });
  await sleep(1200);
  app.send({ type: "resume", sentence: 1 });
  await sleep(first.length_ms);
  const second = await speak(app, 2, "And then a second queue, for all the urgent jobs that can't wait.", [
    { act: "draw", mark: { ...box, shape: "s2", x: 620, y: 260, label: "Urgent", colour: "yellow" }, start_ms: 200, end_ms: 3000 },
  ]);
  await sleep(1400);
  app.send({ type: "stop", sentence: 2 });
  app.send({ type: "caption", who: "you", text: "No, no second queue." });
  app.voice(2, second.samples);
}

if (argv[1] === fileURLToPath(import.meta.url)) {
  const app = await startFakeApp({ port: 4747 });
  log(`Open ${app.url} and press Join. Ctrl+C ends it.`);
  await script(app);
}
