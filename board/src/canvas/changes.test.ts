import { describe, expect, test } from "vitest";

import { Changes, type Seen } from "./changes";

type Shape = Seen & Readonly<Record<string, unknown>>;

const box = (id: string, more: Record<string, unknown> = {}): Shape => ({ id, isDeleted: false, x: 1, ...more });
const label = (of: string, more: Record<string, unknown> = {}): Shape =>
  box(`${of}-label`, { containerId: of, text: "API", width: 30, ...more });
const none = new Set<string>();
const ids = (elements: readonly Seen[]): string[] => elements.map((e) => e.id);

/** A page that has drawn the agent's box `a` and its label. */
const drawn = (): Changes => {
  const changes = new Changes();
  changes.wrote(box("a"), "agent");
  changes.wrote(label("a"), "agent");
  return changes;
};

const flush = (changes: Changes, scene: Shape[]) => {
  const report = changes.collect(scene, none);
  changes.sent(scene, report);
  return { changed: ids(report.changed), removed: report.removed };
};

describe("whose change it is", () => {
  test("what the page wrote is not reported", () => {
    expect(flush(drawn(), [box("a"), label("a")])).toEqual({ changed: [], removed: [] });
  });

  test("what the person made is, until it has gone out", () => {
    const changes = new Changes();
    const scene = [box("mine")];
    expect(ids(changes.collect(scene, none).changed)).toEqual(["mine"]);
    expect(flush(changes, scene).changed).toEqual(["mine"]);
    expect(flush(changes, scene).changed).toEqual([]);
  });

  test("moving a labelled box reports the pair", () => {
    expect(flush(drawn(), [box("a", { x: 9 }), label("a")]).changed).toEqual(["a", "a-label"]);
  });

  test("editing the words reports the pair", () => {
    expect(flush(drawn(), [box("a"), label("a", { text: "APIs" })]).changed).toEqual(["a", "a-label"]);
  });

  test("a person's own labelled shape sends its label's new place with it", () => {
    const changes = new Changes();
    flush(changes, [box("p"), label("p", { x: 5 })]);
    expect(flush(changes, [box("p", { x: 90 }), label("p", { x: 95 })]).changed).toEqual(["p", "p-label"]);
  });

  test("a label remeasured by a font has not been edited", () => {
    const changes = drawn();
    expect(flush(changes, [box("a"), label("a", { width: 31, x: 2, version: 4 })]).changed).toEqual([]);
    expect(changes.isTheirs([box("a"), label("a", { width: 31 })])).toBe(false);
  });

  test.each(["endArrowhead", "textAlign", "index", "frameId", "scale", "crop", "name"])(
    "a change of %s is reported",
    (field) => {
      expect(flush(drawn(), [box("a", { [field]: "new" }), label("a")]).changed).toContain("a");
    },
  );

  test("bookkeeping is not a change", () => {
    const scene = [box("a", { version: 9, versionNonce: 9, updated: 9, status: "saved" }), label("a")];
    expect(flush(drawn(), scene).changed).toEqual([]);
  });

  test("touching either half makes both the person's", () => {
    const moved = drawn();
    expect(moved.isTheirs([box("a"), label("a")])).toBe(false);
    expect(moved.isTheirs([box("a", { x: 9 }), label("a")])).toBe(true);
    expect(moved.isTheirs([box("a"), label("a")])).toBe(true);
    expect(drawn().isTheirs([box("a"), label("a", { text: "x" })])).toBe(true);
  });

  test("an arrow tied to a box is reported but does not take the box over", () => {
    const changes = drawn();
    const tied = [box("a", { boundElements: [{ id: "arrow", type: "arrow" }] }), label("a")];
    expect(changes.isTheirs(tied)).toBe(false);
    // It is the page's own report, not the person's change.
    const report = changes.collect(tied, none);
    expect(ids(report.changed)).toEqual([]);
    expect(ids(report.followed)).toEqual(["a"]);
    changes.sent(tied, report);
    expect(changes.collect(tied, none).followed).toEqual([]);
  });

  test("a tied arrow that followed its box is still the agent's", () => {
    const arrow = (more: Record<string, unknown>) =>
      box("r", { startBinding: { elementId: "a", gap: 6 }, points: [[0, 0], [10, 0]], ...more });
    const changes = drawn();
    changes.wrote(arrow({}), "agent");
    const followed = arrow({ x: 40, points: [[0, 0], [30, 5]], startBinding: { elementId: "a", gap: 8 } });
    expect(changes.isTheirs([followed])).toBe(false);
    expect(changes.isTheirs([arrow({ points: [[0, 0], [5, 9], [10, 0]] })])).toBe(true);
  });

  test("an arrow the person unties or recolours is theirs", () => {
    for (const change of [{ startBinding: null }, { strokeColor: "red" }]) {
      const changes = drawn();
      const arrow = box("r", { startBinding: { elementId: "a" }, points: [[0, 0]] });
      changes.wrote(arrow, "agent");
      expect(changes.isTheirs([{ ...arrow, ...change }])).toBe(true);
    }
  });

  test("deleting is a removal, once; undoing it is a change", () => {
    const changes = drawn();
    const gone = [box("a", { isDeleted: true }), label("a", { isDeleted: true })];
    expect(flush(changes, gone).removed).toEqual(["a", "a-label"]);
    expect(flush(changes, gone).removed).toEqual([]);
    expect(flush(changes, [box("a"), label("a")]).changed).toEqual(["a", "a-label"]);
  });

  test("what left the board altogether is removed, once", () => {
    const changes = drawn();
    expect(flush(changes, [box("other")])).toEqual({ changed: ["other"], removed: ["a", "a-label"] });
    expect(flush(changes, [box("other")]).removed).toEqual([]);
  });

  test("what never reached the app can vanish quietly", () => {
    expect(flush(new Changes(), [box("x", { isDeleted: true })]).removed).toEqual([]);
  });

  test("a busy unit waits, label and all", () => {
    expect(new Changes().collect([box("a"), label("a")], new Set(["a"])).changed).toEqual([]);
  });

  test("neighbours renumbered by the page's own writing are not the person's", () => {
    const changes = drawn();
    const clean = changes.clean([box("a"), label("a")]);
    const after = [box("a", { index: "a5" }), label("a", { index: "a6" })];
    changes.absorb(after, clean);
    expect(flush(changes, after).changed).toEqual([]);
  });

  test("an edit still waiting to go out is not absorbed", () => {
    const changes = drawn();
    const edited = [box("a", { x: 9 }), label("a")];
    changes.absorb(edited, changes.clean(edited));
    expect(flush(changes, edited).changed).toContain("a");
  });

  test("after a board, what the app lacks is reported again, but not the agent's untouched box", () => {
    const changes = drawn();
    changes.wrote(box("lost"), "app");
    changes.appHas(none);
    expect(flush(changes, [box("a"), label("a"), box("lost")]).changed).toEqual(["lost"]);
  });

  test("after a board, an agent box the person edited is reported again", () => {
    const changes = drawn();
    const scene = [box("a", { x: 9 }), label("a")];
    flush(changes, scene);
    changes.appHas(none);
    expect(flush(changes, scene).changed).toEqual(["a", "a-label"]);
  });

  test("a stale deletion is reported again", () => {
    const changes = drawn();
    const gone = [box("a", { isDeleted: true }), label("a", { isDeleted: true })];
    flush(changes, gone);
    changes.stale("a");
    expect(flush(changes, gone).removed).toEqual(["a"]);
  });
});

describe("a thing the person only moved", () => {
  test("is theirs until the app says it is only placed, and then it is the agent's again", () => {
    const changes = drawn();
    const moved = [box("a", { x: 90 }), label("a", { x: 95 })];
    expect(changes.isTheirs(moved)).toBe(true);
    changes.place("a");
    expect(changes.isTheirs(moved)).toBe(false);
  });

  test("a move of it still goes out, and it stays the agent's", () => {
    const changes = drawn();
    changes.place("a");
    expect(flush(changes, [box("a", { x: 90 }), label("a", { x: 95 })]).changed).toEqual(["a", "a-label"]);
    // Dragged again later, it is reported again.
    expect(flush(changes, [box("a", { x: 190 }), label("a", { x: 195 })]).changed).toEqual(["a", "a-label"]);
    expect(changes.isTheirs([box("a", { x: 190 }), label("a", { x: 195 })])).toBe(false);
  });

  test("new words in it are an edit, placed or not", () => {
    const changes = drawn();
    changes.place("a");
    expect(changes.isTheirs([box("a", { x: 90 }), label("a", { text: "APIs" })])).toBe(true);
  });
});
