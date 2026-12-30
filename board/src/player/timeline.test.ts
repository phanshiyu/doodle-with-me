import { describe, expect, test } from "vitest";

import { strokeId, type Mark, type Stroke } from "../protocol";
import { poseAt } from "./pen";
import { DUCKED, Timeline, type Clock, type Effect, type Say } from "./timeline";

const at = (now: number): Clock => ({ now, heard: now });
/** `ms` of sound. */
const pcm = (ms: number, rate = 24_000): Int16Array => new Int16Array((ms * rate) / 1000);
const mark = (shape: string): Mark => ({
  shape,
  kind: "box",
  x: 0,
  y: 0,
  width: 100,
  height: 50,
  label: "Queue",
  colour: "yellow",
});
type Drawing = Stroke & { act: "draw" };
const stroke = (shape: string, start_ms = 100, end_ms = 600): Drawing => ({ act: "draw", mark: mark(shape), start_ms, end_ms });
const say = (
  sentence: number,
  strokes: Stroke[] = [stroke(`s${String(sentence)}`)],
  rate = 24_000,
): Say => ({
  type: "say",
  sentence,
  text: `Sentence ${String(sentence)}.`,
  rate,
  words: [],
  length_ms: 1000,
  strokes,
});

const sent = (effects: Effect[]) => effects.flatMap((e) => (e.type === "send" ? [e.message] : []));
const played = (effects: Effect[]) =>
  effects.flatMap((e) => (e.type === "play" ? [e.sentence] : []));
const finished = (effects: Effect[]) =>
  effects.flatMap((e) => (e.type === "finish" ? [strokeId(e.stroke)] : []));
const dropped = (effects: Effect[]) => effects.flatMap((e) => (e.type === "drop" ? [strokeId(e.stroke)] : []));
const levels = (effects: Effect[]) => effects.flatMap((e) => (e.type === "level" ? [e.level] : []));

/** Ticks every 25 ms from `from` to `to`. */
const run = (timeline: Timeline, from: number, to: number): Effect[] => {
  const out: Effect[] = [];
  for (let now = from; now <= to; now += 25) out.push(...timeline.tick(at(now)));
  return out;
};

/** One sentence with a second of sound, all sent at once. */
const speaking = (timeline = new Timeline(), sentence = 1, now = 0): Effect[] => [
  ...timeline.say(say(sentence), at(now)),
  ...timeline.sound(sentence, pcm(1000), at(now)),
  ...timeline.sayDone(sentence, at(now)),
];

describe("playing", () => {
  test("sound is placed end to end, in order", () => {
    const timeline = new Timeline();
    timeline.say(say(1), at(0));
    const first = timeline.sound(1, pcm(200), at(0));
    const second = timeline.sound(1, pcm(200), at(10));
    expect([...first, ...second].flatMap((e) => (e.type === "play" ? [e.at] : []))).toEqual([30, 230]);
  });

  test("the words show when their own sentence starts, not when it arrives", () => {
    const timeline = new Timeline();
    const shown = (effects: Effect[]) => effects.flatMap((e) => (e.type === "speaking" && e.on ? [e.text] : []));
    expect(shown([...speaking(timeline, 1), ...speaking(timeline, 2)])).toEqual(["Sentence 1."]);
    expect(shown(run(timeline, 25, 900))).toEqual([]);
    expect(shown(run(timeline, 925, 2000))).toEqual(["Sentence 2."]);
  });

  test("each sentence plays at its own rate", () => {
    const timeline = new Timeline();
    timeline.say(say(1, [], 8_000), at(0));
    timeline.say(say(2, [], 48_000), at(0));
    timeline.sound(1, pcm(200, 8_000), at(0));
    timeline.sound(2, pcm(300, 48_000), at(0));
    timeline.sayDone(1, at(0));
    timeline.sayDone(2, at(0));
    const first = run(timeline, 25, 400);
    expect(first.flatMap((e) => (e.type === "play" ? [{ rate: e.rate, at: e.at }] : []))).toEqual([
      { rate: 48_000, at: 280 },
    ]);
    const second = run(timeline, 425, 700);
    expect(sent(second).filter((m) => m.type === "progress").at(-1)).toMatchObject({ sentence: 2 });
    expect(sent(second).at(-1)).toEqual({ type: "played", sentence: 2 });
  });

  test("progress comes every 100 ms, then played, once", () => {
    const timeline = new Timeline();
    speaking(timeline);
    const messages = sent(run(timeline, 25, 1500));
    const progress = messages.filter((m) => m.type === "progress");
    expect(progress.length).toBeGreaterThanOrEqual(9);
    expect(progress.at(-1)).toMatchObject({ finished: ["s1"] });
    expect(messages.filter((m) => m.type === "played")).toEqual([{ type: "played", sentence: 1 }]);
    expect(timeline.busy).toBe(false);
  });

  test("the pen waits for the sound: no sound, no drawing", () => {
    const timeline = new Timeline();
    timeline.say(say(1), at(0));
    const out = run(timeline, 25, 2000);
    expect(finished(out)).toEqual([]);
    expect(out.filter((e) => e.type === "draw")).toEqual([]);
  });

  test("the pen stands still when the sound runs dry, and goes on when more comes", () => {
    const timeline = new Timeline();
    timeline.say(say(1), at(0));
    timeline.sound(1, pcm(300), at(0));
    expect(finished(run(timeline, 25, 2000))).toEqual([]);
    timeline.sound(1, pcm(700), at(2000));
    expect(finished(run(timeline, 2025, 2600))).toEqual(["s1"]);
  });

  test("played_ms counts what left the speaker, not what was placed", () => {
    const timeline = new Timeline();
    speaking(timeline);
    const out = timeline.tick({ now: 400, heard: 280 });
    expect(sent(out)).toEqual([{ type: "progress", sentence: 1, played_ms: 250, finished: [] }]);
  });

  test("strokes that outlast the sound are finished before played", () => {
    const timeline = new Timeline();
    timeline.say(say(1, [stroke("late", 300, 900)]), at(0));
    timeline.sound(1, pcm(200), at(0));
    timeline.sayDone(1, at(0));
    const out = run(timeline, 25, 1200);
    const order = out.flatMap((e) =>
      e.type === "finish" ? ["finish"] : e.type === "send" && e.message.type === "played" ? ["played"] : [],
    );
    expect(order).toEqual(["finish", "played"]);
  });

  test("a sentence with no sound and no strokes ends at say_done", () => {
    const timeline = new Timeline();
    timeline.say(say(1, []), at(0));
    expect(sent(timeline.sayDone(1, at(10)))).toEqual([{ type: "played", sentence: 1 }]);
  });

  test("sentences line up: the second sounds only after the first has ended", () => {
    const timeline = new Timeline();
    timeline.say(say(1), at(0));
    timeline.sound(1, pcm(1000), at(0));
    timeline.sayDone(1, at(0));
    expect(played(timeline.say(say(2), at(5)))).toEqual([]);
    expect(played(timeline.sound(2, pcm(500), at(5)))).toEqual([]);
    const out = run(timeline, 25, 1100);
    expect(played(out)).toEqual([2]);
    expect(finished(out)).toEqual(["s1"]);
  });

  test("repeated or old sentences and stray sound never play", () => {
    const timeline = new Timeline();
    speaking(timeline);
    const out = [
      ...timeline.say(say(1), at(10)),
      ...timeline.sound(1, pcm(100), at(20)),
      ...timeline.sound(9, pcm(100), at(20)),
      ...run(timeline, 25, 1500),
      // Again, once the real one is over.
      ...speaking(timeline, 1, 1600),
      ...run(timeline, 1625, 3000),
    ];
    expect(played(out)).toEqual([]);
    expect(finished(out)).toEqual(["s1"]);
    expect(sent(out).filter((m) => m.type === "played")).toHaveLength(1);
    expect(timeline.busy).toBe(false);
  });

  test("after a reset the next sentence starts at once", () => {
    const timeline = new Timeline();
    timeline.say(say(1), at(0));
    timeline.sound(1, pcm(20_000), at(0));
    timeline.reset();
    timeline.say(say(2), at(100));
    const [play] = timeline.sound(2, pcm(100), at(100)).filter((e) => e.type === "play");
    expect(play?.at).toBe(130);
  });
});

describe("duck and resume", () => {
  test("duck drops the voice to a fifth and holds the pen; resume lets it catch up", () => {
    const timeline = new Timeline();
    speaking(timeline);
    run(timeline, 25, 200);
    expect(levels(timeline.duck(at(200)))).toEqual([DUCKED]);
    const quiet = run(timeline, 225, 800);
    expect(quiet.filter((e) => e.type === "draw" || e.type === "finish")).toEqual([]);
    expect(levels(timeline.resume(at(800)))).toEqual([1]);
    // Three times the voice's pace: not there at once, there soon.
    expect(finished(run(timeline, 825, 875))).toEqual([]);
    expect(finished(run(timeline, 900, 1000))).toEqual(["s1"]);
  });

  test("progress goes on while ducked, because the voice does", () => {
    const timeline = new Timeline();
    speaking(timeline);
    timeline.duck(at(100));
    const times = sent(run(timeline, 125, 600)).flatMap((m) => (m.type === "progress" ? [m.played_ms] : []));
    expect(times.at(-1)).toBeGreaterThan(times[0] ?? 0);
  });

  test("a ducked sentence ends and says played; its box waits for resume", () => {
    const timeline = new Timeline();
    speaking(timeline);
    timeline.duck(at(50));
    const ended = run(timeline, 75, 1500);
    expect(sent(ended).filter((m) => m.type === "played")).toHaveLength(1);
    expect(finished(ended)).toEqual([]);
    expect(timeline.busy).toBe(true);
    timeline.resume(at(1500));
    expect(finished(run(timeline, 1525, 1900))).toEqual(["s1"]);
    expect(timeline.busy).toBe(false);
  });

  test("a sentence that starts while ducked starts ducked", () => {
    const timeline = new Timeline();
    speaking(timeline);
    timeline.duck(at(10));
    run(timeline, 25, 1200);
    const next = [...speaking(timeline, 2, 1200), ...run(timeline, 1225, 2000)];
    expect(levels(next)).toEqual([]);
    expect(finished(next)).toEqual([]);
    expect(played(next)).toEqual([2]);
  });

  test("duck with nothing playing still counts for what comes", () => {
    const timeline = new Timeline();
    expect(levels(timeline.duck(at(0)))).toEqual([DUCKED]);
    speaking(timeline, 1, 10);
    expect(finished(run(timeline, 25, 900))).toEqual([]);
  });
});

describe("stop", () => {
  test("silences, drops the half-drawn box and says how far it got", () => {
    const timeline = new Timeline();
    speaking(timeline);
    run(timeline, 25, 300);
    const out = timeline.stop(1, at(330));
    expect(out).toContainEqual({ type: "silence", sentence: 1 });
    expect(dropped(out)).toEqual(["s1"]);
    expect(sent(out)).toEqual([{ type: "stopped", sentence: 1, played_ms: 300, finished: [] }]);
    expect(run(timeline, 350, 2000)).toEqual([]);
  });

  test("keeps a box that was already finished", () => {
    const timeline = new Timeline();
    speaking(timeline);
    run(timeline, 25, 800);
    const out = timeline.stop(1, at(830));
    expect(dropped(out)).toEqual([]);
    expect(sent(out)).toMatchObject([{ type: "stopped", finished: ["s1"] }]);
  });

  test("ends ducking", () => {
    const timeline = new Timeline();
    speaking(timeline);
    timeline.duck(at(10));
    expect(levels(timeline.stop(1, at(20)))).toEqual([1]);
    speaking(timeline, 2, 30);
    expect(finished(run(timeline, 50, 1200))).toEqual(["s2"]);
  });

  test("drops queued sentences up to its number and plays the next one", () => {
    const timeline = new Timeline();
    speaking(timeline, 1);
    speaking(timeline, 2, 5);
    speaking(timeline, 3, 6);
    const out = timeline.stop(2, at(100));
    expect(played(out)).toEqual([3]);
    // The cut sentence 1 gets a last report; the answer is about sentence 2.
    expect(sent(out)).toEqual([
      { type: "progress", sentence: 1, played_ms: 70, finished: [] },
      { type: "stopped", sentence: 2, played_ms: 0, finished: [] },
    ]);
  });

  test("of a later sentence only, leaves the one playing alone", () => {
    const timeline = new Timeline();
    speaking(timeline, 2);
    const out = timeline.stop(1, at(100));
    expect(out.filter((e) => e.type === "silence")).toEqual([]);
    expect(finished(run(timeline, 125, 900))).toEqual(["s2"]);
  });

  test("after a ducked sentence has ended still takes its half-drawn box away", () => {
    const timeline = new Timeline();
    speaking(timeline);
    timeline.duck(at(20));
    run(timeline, 25, 1500);
    const out = timeline.stop(1, at(1500));
    expect(dropped(out)).toEqual(["s1"]);
    expect(sent(out)).toMatchObject([{ type: "stopped", sentence: 1, played_ms: 1000, finished: [] }]);
    expect(timeline.busy).toBe(false);
  });

  test("counts a box that was finished on resume, after its sentence had ended", () => {
    const timeline = new Timeline();
    speaking(timeline);
    timeline.duck(at(20));
    run(timeline, 25, 1500);
    timeline.resume(at(1500));
    run(timeline, 1525, 2000);
    expect(sent(timeline.stop(1, at(2000)))).toMatchObject([{ type: "stopped", finished: ["s1"] }]);
  });

  test("before anything arrived, keeps it out when it does", () => {
    const timeline = new Timeline();
    timeline.stop(4, at(0));
    const out = [...speaking(timeline, 4, 10), ...speaking(timeline, 3, 20), ...run(timeline, 25, 2000)];
    expect(played(out)).toEqual([]);
    expect(finished(out)).toEqual([]);
  });

  test("reset drops everything and says nothing", () => {
    const timeline = new Timeline();
    speaking(timeline);
    speaking(timeline, 2, 5);
    const out = timeline.reset();
    expect(dropped(out)).toEqual(["s1"]);
    expect(sent(out)).toEqual([]);
    expect(run(timeline, 25, 3000)).toEqual([]);
  });
});

// Every order of the things that can happen to two sentences, keeping only the order the app guarantees:
// a sentence's say comes before its sound, and its sound before say_done.
type Op = "say1" | "sound1" | "done1" | "say2" | "sound2" | "done2" | "duck" | "resume" | "stop1" | "stop2" | "late1";

const orders = (ops: Op[]): Op[][] =>
  ops.length === 0 ? [[]] : ops.flatMap((op, i) => orders(ops.toSpliced(i, 1)).map((rest) => [op, ...rest]));

const valid = (order: Op[]): boolean => {
  const before = (a: Op, b: Op): boolean =>
    !order.includes(a) || !order.includes(b) || order.indexOf(a) < order.indexOf(b);
  return (
    before("say1", "sound1") &&
    before("sound1", "done1") &&
    before("say2", "sound2") &&
    before("sound2", "done2") &&
    before("say1", "say2")
  );
};

/** Applies the order with `gap` ms between, checking after every step that nothing stopped comes back. */
const check = (order: Op[], gap: number): void => {
  const timeline = new Timeline();
  const ended = new Set<number>();
  let stopped = 0;
  let ducked = false;
  let now = 0;
  const shapes = new Set<string>();
  const assertClean = (effects: Effect[], op: string): void => {
    for (const effect of effects) {
      const label = `${order.join(" ")} (gap ${String(gap)}) at ${op}`;
      if (effect.type === "send" && effect.message.type === "played") ended.add(effect.message.sentence);
      if (effect.type === "play") expect(effect.sentence, label).toBeGreaterThan(stopped);
      if (effect.type === "draw" || effect.type === "finish") {
        expect(Number(strokeId(effect.stroke).slice(1)), label).toBeGreaterThan(stopped);
        if (effect.type === "finish") {
          expect(shapes.has(strokeId(effect.stroke)), `${label}: finished twice`).toBe(false);
          shapes.add(strokeId(effect.stroke));
        }
        expect(ducked && (effect.type === "finish" || effect.pen > 0), `${label}: pen moved while ducked`).toBe(false);
      }
    }
  };
  const apply = (op: Op): Effect[] => {
    switch (op) {
      case "say1":
        return timeline.say(say(1), at(now));
      case "say2":
        return timeline.say(say(2), at(now));
      case "sound1":
      case "late1":
        return timeline.sound(1, pcm(700), at(now));
      case "sound2":
        return timeline.sound(2, pcm(700), at(now));
      case "done1":
        return timeline.sayDone(1, at(now));
      case "done2":
        return timeline.sayDone(2, at(now));
      case "duck": {
        const effects = timeline.duck(at(now));
        ducked = true;
        return effects;
      }
      case "resume":
        ducked = false;
        return timeline.resume(at(now));
      case "stop1":
      case "stop2":
        ducked = false;
        stopped = Math.max(stopped, op === "stop1" ? 1 : 2);
        return timeline.stop(op === "stop1" ? 1 : 2, at(now));
    }
  };
  for (const op of order) {
    assertClean(apply(op), op);
    const until = now + gap;
    while (now < until) {
      now += 25;
      assertClean(timeline.tick(at(now)), `tick after ${op}`);
    }
  }
  ducked = false;
  assertClean(timeline.resume(at(now)), "end");
  assertClean(run(timeline, now + 25, now + 4000), "drain");
  // Whatever was not stopped and arrived whole, with nothing unfinished ahead of it, has ended with
  // its box drawn.
  let blocked = false;
  for (const n of [1, 2]) {
    if (n <= stopped || !order.includes(n === 1 ? "say1" : "say2")) continue;
    const whole = order.includes(n === 1 ? "sound1" : "sound2") && order.includes(n === 1 ? "done1" : "done2");
    blocked ||= !whole;
    if (blocked) continue;
    const label = `${order.join(" ")} (gap ${String(gap)}): sentence ${String(n)}`;
    expect(ended.has(n), `${label} never ended`).toBe(true);
    expect(shapes.has(`s${String(n)}`), `${label} left its box undrawn`).toBe(true);
  }
  if (!blocked) expect(timeline.busy, order.join(" ")).toBe(false);
};

describe("every order", () => {
  const cases: Op[][] = [
    ["say1", "sound1", "done1", "duck", "resume", "stop1", "late1"],
    ["say1", "sound1", "say2", "sound2", "stop1", "duck", "late1"],
    ["say1", "sound1", "done1", "say2", "sound2", "duck", "stop2"],
    ["say1", "sound1", "done1", "duck", "resume", "duck", "stop1"],
    ["say1", "sound1", "say2", "sound2", "done2", "stop1", "duck", "resume"],
    ["say1", "sound1", "done1", "say2", "sound2", "done2", "duck", "resume"],
  ];
  test.each(cases.map((ops) => ({ ops, name: ops.join(" ") })))("$name", ({ ops }) => {
    const all = orders(ops).filter(valid);
    expect(all.length).toBeGreaterThan(100);
    for (const order of all) for (const gap of [0, 50, 900]) check(order, gap);
  });
});

describe("the pen", () => {
  const box = stroke("p", 100, 1100);
  test("nothing before the start", () => {
    expect(poseAt(box, 50).visible).toBe(false);
  });
  test("drags out first, types after, ends whole", () => {
    const early = poseAt(box, 200);
    expect(early.width).toBeLessThan(box.mark.width);
    expect(early.label).toBe("");
    const late = poseAt(box, 900);
    expect(late.width).toBe(box.mark.width);
    expect(late.label.length).toBeGreaterThan(0);
    expect(poseAt(box, 1100)).toEqual({ visible: true, width: 100, height: 50, label: "Queue", points: [] });
  });
});

describe("after the voice has ended", () => {
  /** A sentence whose voice is over while the pen, paused, still has its stroke to do. */
  const trailing = (): Timeline => {
    const timeline = new Timeline();
    timeline.say(say(1, [stroke("p", 100, 600)]), at(0));
    timeline.sound(1, pcm(100), at(0));
    timeline.sayDone(1, at(0));
    timeline.duck(at(20));
    run(timeline, 40, 400);
    return timeline;
  };

  test("a stroke finished later is still reported", () => {
    const timeline = trailing();
    const out = [...timeline.resume(at(425)), ...run(timeline, 450, 2000)];
    expect(sent(out).filter((m) => m.type === "progress").at(-1)).toMatchObject({ sentence: 1, finished: ["p"] });
  });

  test("a stop takes back the newest first", () => {
    const timeline = trailing();
    timeline.say(say(2, [stroke("q", 100, 600)]), at(400));
    timeline.sound(2, pcm(100), at(400));
    expect(dropped(timeline.stop(2, at(420)))).toEqual(["q", "p"]);
  });
});

describe("a drawing without a word", () => {
  const silent = (sentence: number): Say => ({ ...say(sentence), length_ms: 0 });

  test("it draws at the pen's own speed, with no sound and nobody talking", () => {
    const timeline = new Timeline();
    const out = [...timeline.say(silent(1), at(0)), ...timeline.sayDone(1, at(0)), ...run(timeline, 0, 700)];
    expect(finished(out)).toEqual(["s1"]);
    expect(played(out)).toEqual([]);
    expect(out.filter((e) => e.type === "speaking" && e.on)).toEqual([]);
    expect(sent(out).at(-1)).toEqual({ type: "played", sentence: 1 });
  });

  test("it waits its turn between two sentences", () => {
    const timeline = new Timeline();
    timeline.say(say(1), at(0));
    timeline.sound(1, pcm(1000), at(0));
    timeline.sayDone(1, at(0));
    timeline.say(silent(2), at(10));
    timeline.sayDone(2, at(10));
    timeline.say(say(3), at(20));
    const early = run(timeline, 25, 900);
    expect(finished(early)).toEqual(["s1"]);
    const later = run(timeline, 925, 2000);
    expect(finished(later)).toEqual(["s2"]);
    expect(sent(later)).toContainEqual({ type: "played", sentence: 2 });
  });

  test("a stop in the middle takes back what was not finished", () => {
    const timeline = new Timeline();
    timeline.say(silent(1), at(0));
    timeline.sayDone(1, at(0));
    run(timeline, 25, 300);
    const out = timeline.stop(1, at(300));
    expect(dropped(out)).toEqual(["s1"]);
    expect(sent(out).at(-1)).toMatchObject({ type: "stopped", sentence: 1, finished: [] });
  });
});

describe("a kept drawing", () => {
  const kept = (sentence: number): Say => ({ ...say(sentence), length_ms: 0, kept: true });

  test("talking does not pause it", () => {
    const timeline = new Timeline();
    timeline.say(kept(1), at(0));
    timeline.sayDone(1, at(0));
    timeline.duck(at(10));
    const out = run(timeline, 25, 900);
    expect(finished(out)).toEqual(["s1"]);
    expect(sent(out).at(-1)).toEqual({ type: "played", sentence: 1 });
  });

  test("an ordinary stop does not take it, and what is said stays stopped", () => {
    const timeline = new Timeline();
    timeline.say(say(1), at(0));
    timeline.say(kept(2), at(0));
    timeline.sayDone(2, at(0));
    const out = timeline.stop(3, at(100));
    expect(dropped(out)).toEqual(["s1"]);
    // The voiced one is gone; the kept one comes next and is drawn.
    const later = run(timeline, 125, 1_000);
    expect(finished(later)).toEqual(["s2"]);
    // A sentence numbered below the stop never starts.
    expect(timeline.say(say(3), at(1_100)).some((e) => e.type === "draw")).toBe(false);
  });

  test("a stop of the kept ones takes only them, and says what they had finished", () => {
    const timeline = new Timeline();
    timeline.say(say(1), at(0));
    timeline.sound(1, pcm(1000), at(0));
    timeline.sayDone(1, at(0));
    timeline.say(kept(2), at(0));
    timeline.sayDone(2, at(0));
    const out = timeline.stop(2, at(100), true);
    // The voice goes on; no level change, no stop of the ordinary sentence.
    expect(levels(out)).toEqual([]);
    expect(sent(out).at(-1)).toMatchObject({ type: "stopped", sentence: 2, finished: [] });
    const later = run(timeline, 125, 1_200);
    expect(finished(later)).toEqual(["s1"]);
    // And a later ordinary sentence is not refused as stopped.
    timeline.say(say(4), at(1_300));
    timeline.sound(4, pcm(500), at(1_300));
    expect(played(run(timeline, 1_325, 1_400))).toEqual([]);
    expect(timeline.busy).toBe(true);
  });
});
