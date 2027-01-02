// A sound file for the browser's pretend microphone: silence, or a steady tone that is louder than
// the page's mark for talking and that speech will find no words in.

import { Buffer } from "node:buffer";
import { writeFileSync } from "node:fs";

const RATE = 48_000;

export const writeWav = (path: string, tone: boolean): void => {
  const samples = RATE * 2;
  const data = Buffer.alloc(samples * 2);
  if (tone) {
    for (let i = 0; i < samples; i += 1) data.writeInt16LE(Math.round(Math.sin((2 * Math.PI * 220 * i) / RATE) * 12_000), i * 2);
  }
  const head = Buffer.alloc(44);
  head.write("RIFF", 0);
  head.writeUInt32LE(36 + data.length, 4);
  head.write("WAVEfmt ", 8);
  head.writeUInt32LE(16, 16);
  head.writeUInt16LE(1, 20);
  head.writeUInt16LE(1, 22);
  head.writeUInt32LE(RATE, 24);
  head.writeUInt32LE(RATE * 2, 28);
  head.writeUInt16LE(2, 32);
  head.writeUInt16LE(16, 34);
  head.write("data", 36);
  head.writeUInt32LE(data.length, 40);
  writeFileSync(path, Buffer.concat([head, data]));
};
