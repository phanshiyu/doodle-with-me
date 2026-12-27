import { describe, expect, test } from "vitest";

import { FRAME, OUTPUT_RATE, Resampler } from "./resample";

/** A second of a tone, pushed in the 128-sample blocks a worklet gets. */
const feed = (rate: number, hz: number): Int16Array[] => {
  const resampler = new Resampler(rate);
  const frames: Int16Array[] = [];
  for (let start = 0; start < rate; start += 128) {
    const block = Float32Array.from({ length: 128 }, (_, i) => 0.5 * Math.sin((2 * Math.PI * hz * (start + i)) / rate));
    frames.push(...resampler.push(block));
  }
  return frames;
};

/** Root mean square after the filter has filled, as a share of the input's. */
const gain = (frames: Int16Array[]): number => {
  const samples = frames.slice(2).flatMap((frame) => [...frame]);
  const rms = Math.sqrt(samples.reduce((sum, s) => sum + (s / 32767) ** 2, 0) / samples.length);
  return rms / (0.5 / Math.SQRT2);
};

describe.each([44_100, 48_000, 16_000, 96_000])("from %i Hz", (rate) => {
  test("frames are 20 ms at 16 kHz, and none go missing", () => {
    const frames = feed(rate, 440);
    expect(frames.every((frame) => frame.length === FRAME)).toBe(true);
    expect(FRAME).toBe(OUTPUT_RATE / 50);
    expect(frames.length).toBeGreaterThanOrEqual(49);
    expect(frames.length).toBeLessThanOrEqual(50);
  });
  test.each([200, 1000, 4000, 6500])("%i Hz comes through whole", (hz) => {
    expect(gain(feed(rate, hz))).toBeGreaterThan(0.98);
    expect(gain(feed(rate, hz))).toBeLessThan(1.02);
  });
});

test.each([8800, 10_000, 15_000, 23_000])("%i Hz at 48 kHz does not fold back", (hz) => {
  expect(gain(feed(48_000, hz))).toBeLessThan(0.002);
});
