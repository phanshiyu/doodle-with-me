import { Resampler } from "./resample";

class Capture extends AudioWorkletProcessor {
  readonly #resampler = new Resampler(sampleRate);

  process(inputs: Float32Array[][]): boolean {
    const channel = inputs[0]?.[0];
    if (channel !== undefined) {
      for (const frame of this.#resampler.push(channel)) this.port.postMessage(frame, [frame.buffer]);
    }
    return true;
  }
}

registerProcessor("capture", Capture);
