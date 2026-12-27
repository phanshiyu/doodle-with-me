import { describe, expect, test } from "vitest";

import type { WireElement } from "../protocol";
import { isSound, scrubbed } from "./received";

const element = (type: string, more: Record<string, unknown> = {}): WireElement => ({
  id: "e",
  type,
  version: 1,
  x: 0,
  y: 0,
  width: 10,
  height: 10,
  ...more,
});

describe("shapes from the app", () => {
  test.each([
    element("rectangle"),
    element("arrow", { points: [[0, 0], [5, 5]], startBinding: null }),
    element("freedraw", { points: [[0, 0]] }),
    element("text", { text: "hi" }),
  ])("$type is taken", (shape) => {
    expect(isSound(shape)).toBe(true);
  });

  test.each([
    element("iframe"),
    element("embeddable", { link: "https://example.com" }),
    element("selection"),
    element("toString"),
    element("arrow"),
    element("line", { points: [[0, "a"]] }),
    element("freedraw"),
    element("text"),
    element("rectangle", { x: "1" }),
    element("rectangle", { groupIds: "g" }),
    element("rectangle", { boundElements: [{}] }),
    element("arrow", { points: [], startBinding: {} }),
  ])("$type with $points$groupIds is refused", (shape) => {
    expect(isSound(shape)).toBe(false);
  });

  test("custom data goes, and only web links stay", () => {
    const clean = scrubbed(element("rectangle", { customData: { html: "<b>" }, link: "https://example.com/a" }));
    expect(clean).not.toHaveProperty("customData");
    expect(clean["link"]).toBe("https://example.com/a");
    for (const link of ["javascript:alert(1)", "data:text/html,x", "file:///etc/hosts", "/call", 7]) {
      expect(scrubbed(element("rectangle", { link }))["link"]).toBeNull();
    }
  });
});
