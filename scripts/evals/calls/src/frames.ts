// The frames of the speech socket: a kind byte, a four byte length, the payload.

import { Buffer } from "node:buffer";

export const MESSAGE = 0;
export const MICROPHONE = 1;
export const VOICE = 2;

export interface Frame {
  readonly kind: number;
  readonly payload: Buffer;
}

export const encode = (kind: number, payload: Buffer): Buffer => {
  const head = Buffer.alloc(5);
  head.writeUInt8(kind, 0);
  head.writeUInt32LE(payload.length, 1);
  return Buffer.concat([head, payload]);
};

/** Cuts a stream into frames. */
export const reader = (take: (frame: Frame) => void): ((chunk: Buffer) => void) => {
  let held = Buffer.alloc(0);
  return (chunk) => {
    held = Buffer.concat([held, chunk]);
    for (;;) {
      if (held.length < 5) return;
      const length = held.readUInt32LE(1);
      if (held.length < 5 + length) return;
      take({ kind: held.readUInt8(0), payload: held.subarray(5, 5 + length) });
      held = held.subarray(5 + length);
    }
  };
};
