import { expect, test } from "vitest";

import { fitted } from "./budget";

/** A picture as long as its side. */
const make = (part: string, size: number): Promise<string> => Promise.resolve(part.repeat(size));

test("pictures together stay within one message, smaller if need be", async () => {
  // Each would fit alone; three of them would not.
  expect((await fitted(["a", "b", "c"], [800, 500], 2000, make)).map((png) => png.length)).toEqual([500, 500, 500]);
  expect((await fitted(["a"], [800, 500], 2000, make)).map((png) => png.length)).toEqual([800]);
  expect(await fitted(["a", "b", "c"], [800, 500], 1000, make)).toEqual([]);
  expect(await fitted(["a"], [800], 2000, () => Promise.resolve(""))).toEqual([]);
});
