// Sound travels in binary frames: one byte of kind, then 16-bit little endian mono.

export const MICROPHONE = 1;
export const VOICE = 2;
export const MICROPHONE_RATE = 16_000;
/** The range a voice may use. Each sentence says its own rate. */
export const MIN_RATE = 8_000;
export const MAX_RATE = 48_000;

export interface Voice {
  sentence: number;
  samples: Int16Array;
}

export function encodeMicrophone(samples: Int16Array): ArrayBuffer {
  const frame = new ArrayBuffer(1 + samples.length * 2);
  const view = new DataView(frame);
  view.setUint8(0, MICROPHONE);
  samples.forEach((sample, i) => {
    view.setInt16(1 + i * 2, sample, true);
  });
  return frame;
}

/** A voice frame: the kind, the sentence as u64, then samples at the rate its `say` gave. */
export function decodeVoice(frame: ArrayBuffer): Voice | undefined {
  const header = 9;
  if (frame.byteLength < header || (frame.byteLength - header) % 2 !== 0) return undefined;
  const view = new DataView(frame);
  if (view.getUint8(0) !== VOICE) return undefined;
  const sentence = Number(view.getBigUint64(1, true));
  if (!Number.isSafeInteger(sentence)) return undefined;
  const samples = new Int16Array((frame.byteLength - header) / 2);
  for (let i = 0; i < samples.length; i++) samples[i] = view.getInt16(header + i * 2, true);
  return { sentence, samples };
}
