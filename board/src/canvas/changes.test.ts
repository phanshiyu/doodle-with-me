import { describe, expect, test } from "vitest";

import { Changes, type Seen } from "./changes";

const box = (id: string, more: Partial<Seen> = {}): Seen => ({ id, isDeleted: false, x: 1, ...more });
const none = new Set<string>();

describe("whose change it is", () => {
  test("what the page wrote is not reported", () => {
    const changes = new Changes();
    changes.wrote(box("a"), "agent");
    expect(changes.collect([box("a")], none)).toEqual({ changed: [], removed: [] });
  });

  test("what the person made or edited is, until it has gone out", () => {
    const changes = new Changes();
    changes.wrote(box("a"), "agent");
    const scene = [box("a", { x: 2 }), box("mine")];
    const report = changes.collect(scene, none);
    expect(report.changed.map((e) => e.id)).toEqual(["a", "mine"]);
    expect(changes.collect(scene, none).changed).toHaveLength(2);
    changes.sent(scene, report);
    expect(changes.collect(scene, none).changed).toEqual([]);
  });

  test("an edited agent box is the person's from then on", () => {
    const changes = new Changes();
    changes.wrote(box("a"), "agent");
    expect(changes.isTheirs(box("a"))).toBe(false);
    expect(changes.isTheirs(box("a", { x: 9 }))).toBe(true);
    expect(changes.isTheirs(box("a"))).toBe(true);
  });

  test("deleting is a removal, once; undoing it is a change", () => {
    const changes = new Changes();
    changes.wrote(box("a"), "agent");
    const gone = [box("a", { isDeleted: true })];
    const report = changes.collect(gone, none);
    expect(report.removed).toEqual(["a"]);
    changes.sent(gone, report);
    expect(changes.collect(gone, none).removed).toEqual([]);
    expect(changes.collect([box("a")], none).changed).toHaveLength(1);
  });

  test("what never reached the app can vanish quietly", () => {
    const changes = new Changes();
    expect(changes.collect([box("x", { isDeleted: true })], none).removed).toEqual([]);
  });

  test("what is still being drawn waits", () => {
    expect(new Changes().collect([box("a")], new Set(["a"])).changed).toEqual([]);
  });

  test("a label remeasured by a font has not been edited, its words have", () => {
    const changes = new Changes();
    const label = box("l", { containerId: "a", text: "API", width: 30 });
    changes.wrote(label, "agent");
    expect(changes.collect([{ ...label, width: 31 }], none).changed).toEqual([]);
    expect(changes.collect([{ ...label, text: "APIs" }], none).changed).toHaveLength(1);
  });

  test("after a board, what the app lacks is reported again, but never the agent's", () => {
    const changes = new Changes();
    changes.wrote(box("agent"), "agent");
    changes.wrote(box("lost"), "app");
    changes.appHas(new Set());
    expect(changes.collect([box("agent"), box("lost")], none).changed.map((e) => e.id)).toEqual(["lost"]);
  });
});
