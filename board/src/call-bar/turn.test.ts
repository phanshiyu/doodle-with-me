import { describe, expect, test } from "vitest";
import { Store, type State, type Status, type Turn } from "../store/store";
import { face, type Kind } from "./turn";

const NOW = 100_000;

const state = (change: Partial<State> = {}): State => ({
  ...new Store().get(),
  line: "open",
  call: "open",
  joined: true,
  microphone: "on",
  ...change,
});

const told = (status: Status, ago = 0, times = 1, since = NOW - ago): Partial<State> => ({
  turn: { status, times, at: NOW - ago, since } satisfies Turn,
});

describe("the one status of the call bar, for every state", () => {
  const table: [string, Partial<State>, Kind, string][] = [
    ["nothing said yet", {}, "ready", "Getting ready…"],
    ["getting ready", told({ state: "getting_ready", waiting_for: "speech" }), "ready", "Getting ready…"],
    ["the person's turn", told({ state: "go_ahead" }), "go", "Go ahead, I'm listening"],
    ["hearing", told({ state: "hearing" }), "hearing", "Hearing you"],
    ["thinking", told({ state: "working", what: "thinking" }), "working", "Claude is thinking"],
    ["reading", told({ state: "working", what: "reading" }), "working", "Claude is reading files"],
    ["searching", told({ state: "working", what: "searching" }), "working", "Claude is searching"],
    ["running", told({ state: "working", what: "running" }), "working", "Claude is running a command"],
    ["drawing", told({ state: "working", what: "drawing" }), "working", "Claude is drawing"],
    ["talking", told({ state: "talking" }), "talking", "Claude is talking"],
    ["speech is gone", told({ state: "cant_hear", why: "speech_gone" }), "cant", "I can't hear any words"],
    ["sound but no words", told({ state: "cant_hear", why: "silent" }), "cant", "I can't hear any words"],
    ["muted", told({ state: "muted" }), "muted", "You're muted"],
    ["lost line", { ...told({ state: "go_ahead" }), line: "lost" }, "lost", "Lost the line. Redialling…"],
    ["connecting", { ...told({ state: "go_ahead" }), line: "connecting" }, "lost", "Lost the line. Redialling…"],
    ["ended", { ...told({ state: "go_ahead" }), call: "ended" }, "ended", "That's a wrap"],
    ["moved to another tab", { line: "moved", call: "ended" }, "ended", "That's a wrap"],
    ["no microphone", { ...told({ state: "go_ahead" }), microphone: "lost" }, "nomic", "No microphone"],
    ["microphone refused", { microphone: "refused" }, "nomic", "No microphone"],
  ];
  test.each(table)("%s", (_, change, kind, words) => {
    const shown = face(state(change), NOW);
    expect(shown.kind).toBe(kind);
    expect(shown.words).toBe(words);
  });

  test("the end beats a lost line, which beats a lost microphone, which beats what the app said", () => {
    const all = { ...told({ state: "hearing" }), microphone: "lost", line: "lost", call: "ended" } as const;
    expect(face(state(all), NOW).kind).toBe("ended");
    expect(face(state({ ...all, call: "open" }), NOW).kind).toBe("lost");
    expect(face(state({ ...all, call: "open", line: "open" }), NOW).kind).toBe("nomic");
  });

  test("it says plainly why it can't hear", () => {
    expect(face(state(told({ state: "cant_hear", why: "speech_gone" })), NOW).hint).toMatch(/speech has stopped/iu);
    expect(face(state(told({ state: "cant_hear", why: "silent" })), NOW).hint).toMatch(/sending sound, but speech hears no words/iu);
  });

  test("the soft sound is for the first go ahead only", () => {
    expect(face(state(told({ state: "go_ahead" }, 0, 1)), NOW).chime).toBe(true);
    expect(face(state(told({ state: "go_ahead" }, 0, 2)), NOW).chime).toBe(false);
    expect(face(state(told({ state: "hearing" }, 0, 1)), NOW).chime).toBe(false);
  });
});

describe("what waits on the clock", () => {
  const waiting = { state: "getting_ready", waiting_for: "speech" } as const;

  test("getting ready names what it waits for after 3 s", () => {
    expect(face(state(told(waiting, 2_999)), NOW).hint).toBe("I can't hear you yet");
    expect(face(state(told({ state: "getting_ready", waiting_for: "agent" }, 2_999)), NOW).hint).toBeUndefined();
    expect(face(state(told(waiting, 3_000)), NOW).hint).toBe("I can't hear you yet: speech is still loading");
    expect(face(state(told({ state: "getting_ready", waiting_for: "microphone" }, 3_000)), NOW).hint).toBe(
      "I can't hear you yet: waiting for the microphone",
    );
    expect(face(state(told({ state: "getting_ready", waiting_for: "agent" }, 3_000)), NOW).hint).toBe(
      "waiting for your agent",
    );
  });

  test("the seconds of work count from 5 s", () => {
    const work = { state: "working", what: "thinking" } as const;
    expect(face(state(told(work, 0, 1, NOW - 4_999)), NOW).seconds).toBeUndefined();
    expect(face(state(told(work, 0, 1, NOW - 5_000)), NOW).seconds).toBe(5);
    expect(face(state(told(work, 0, 1, NOW - 12_400)), NOW).seconds).toBe(12);
  });

  test("over 15 s it adds that the person can still talk", () => {
    const work = { state: "working", what: "reading" } as const;
    expect(face(state(told(work, 0, 1, NOW - 14_999)), NOW).hint).toBeUndefined();
    expect(face(state(told(work, 0, 1, NOW - 15_000)), NOW).hint).toBe("You can still talk");
  });

  test("the hint on cutting in is for the first two times", () => {
    expect(face(state(told({ state: "talking" }, 0, 1)), NOW).hint).toBe("talk any time to cut in");
    expect(face(state(told({ state: "talking" }, 0, 2)), NOW).hint).toBe("talk any time to cut in");
    expect(face(state(told({ state: "talking" }, 0, 3)), NOW).hint).toBeUndefined();
  });
});

describe("the store keeps a stretch of work together", () => {
  test("a change of what it is doing keeps the seconds; another state starts them again", () => {
    const store = new Store();
    store.takeTurn({ state: "working", what: "thinking" }, 1, 1_000);
    store.takeTurn({ state: "working", what: "reading" }, 1, 4_000);
    expect(store.get().turn?.since).toBe(1_000);
    store.takeTurn({ state: "hearing" }, 1, 5_000);
    store.takeTurn({ state: "working", what: "thinking" }, 2, 6_000);
    expect(store.get().turn?.since).toBe(6_000);
  });
});
