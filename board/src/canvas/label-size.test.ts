import { expect, test } from "vitest";

import { LabelSizes } from "./label-size";

test("a label is measured whole, once", () => {
  const measured: string[] = [];
  let perLetter = 20;
  const sizes = new LabelSizes((text) => {
    measured.push(text);
    return text.length * perLetter;
  });
  const box = { shape: "a", label: "A long label", width: 130 };
  const first = sizes.of(box);
  // The font loads and everything measures differently.
  perLetter = 10;
  expect(sizes.of(box)).toBe(first);
  expect(measured).toEqual(["A long label"]);
  expect(first).toBe(13);
  expect(sizes.of({ shape: "b", label: "hi", width: 130 })).toBe(28);
});
