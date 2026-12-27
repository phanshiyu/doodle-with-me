// Turns microphone sound at any rate into 20 ms frames at 16 kHz, through a windowed-sinc low-pass
// filter so that nothing above 8 kHz folds back into the voice.
export const OUTPUT_RATE = 16_000;
export const FRAME = OUTPUT_RATE / 50;

const CUTOFF = 7400;
const TRANSITION = 1200;
const ATTENUATION_DB = 70;
const PHASES = 256;

/** The zeroth-order modified Bessel function, for the Kaiser window. */
function bessel(x: number): number {
  let term = 1;
  let sum = 1;
  for (let k = 1; term > sum * 1e-12; k++) {
    term *= (x / (2 * k)) ** 2;
    sum += term;
  }
  return sum;
}

export class Resampler {
  readonly #step: number;
  readonly #half: number;
  /** The filter sampled at `PHASES` points between two input samples. */
  readonly #kernel: Float32Array;
  #input = new Float32Array(0);
  /** Where in `#input` the next output sample falls. */
  #position: number;
  #frame = new Int16Array(FRAME);
  #filled = 0;

  constructor(inputRate: number) {
    this.#step = inputRate / OUTPUT_RATE;
    const taps = Math.ceil((ATTENUATION_DB - 8) / (2.285 * ((2 * Math.PI * TRANSITION) / inputRate)));
    this.#half = Math.ceil(taps / 2);
    this.#position = this.#half;
    this.#input = new Float32Array(this.#half);
    const beta = 0.1102 * (ATTENUATION_DB - 8.7);
    const cutoff = Math.min(CUTOFF, inputRate * 0.45) / inputRate;
    this.#kernel = new Float32Array(this.#half * PHASES + 2);
    for (let i = 0; i <= this.#half * PHASES; i++) {
      const x = i / PHASES;
      const angle = 2 * Math.PI * cutoff * x;
      const sinc = x === 0 ? 1 : Math.sin(angle) / angle;
      const window = bessel(beta * Math.sqrt(Math.max(0, 1 - (x / this.#half) ** 2))) / bessel(beta);
      this.#kernel[i] = 2 * cutoff * sinc * window;
    }
  }

  /** Takes more input and returns every frame it completes. */
  push(chunk: Float32Array): Int16Array<ArrayBuffer>[] {
    const input = new Float32Array(this.#input.length + chunk.length);
    input.set(this.#input);
    input.set(chunk, this.#input.length);
    const frames: Int16Array<ArrayBuffer>[] = [];
    let position = this.#position;
    while (position + this.#half < input.length) {
      const sample = Math.max(-1, Math.min(1, this.#at(input, position)));
      this.#frame[this.#filled++] = Math.round(sample * 32767);
      if (this.#filled === FRAME) {
        frames.push(this.#frame);
        this.#frame = new Int16Array(FRAME);
        this.#filled = 0;
      }
      position += this.#step;
    }
    const used = Math.max(0, Math.floor(position) - this.#half);
    this.#input = input.slice(used);
    this.#position = position - used;
    return frames;
  }

  #at(input: Float32Array, position: number): number {
    let sum = 0;
    const last = Math.floor(position + this.#half);
    for (let i = Math.ceil(position - this.#half); i <= last; i++) {
      const x = Math.abs(i - position) * PHASES;
      const low = Math.floor(x);
      const a = this.#kernel[low] ?? 0;
      const b = this.#kernel[low + 1] ?? 0;
      sum += (input[i] ?? 0) * (a + (b - a) * (x - low));
    }
    return sum;
  }
}
