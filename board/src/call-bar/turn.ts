import type { Activity, State } from "../store/store";

/** From this long a wait in "Getting ready" names what it waits for. */
export const NAMES_AFTER_MS = 3_000;
/** From this long the agent's work counts the seconds. */
export const COUNTS_AFTER_MS = 5_000;
/** From this long the bar also says that the person may talk. */
export const MAY_TALK_AFTER_MS = 15_000;
/** The first times the agent's voice is shown, the bar says how to cut in. */
export const CUT_IN_HINT_TIMES = 2;

export type Kind = "ready" | "go" | "hearing" | "working" | "talking" | "cant" | "muted" | "lost" | "ended" | "nomic";

/** What the call bar shows about whose turn it is. Always exactly one. */
export interface Face {
  kind: Kind;
  words: string;
  /** A second line that may come and go without the words changing. */
  hint?: string;
  /** The seconds the agent has been at it. Not read out. */
  seconds?: number;
  /** The first time the person's turn is shown: a soft sound goes with it. */
  chime: boolean;
}

const WORK: Record<Activity, string> = {
  thinking: "Claude is thinking",
  reading: "Claude is reading files",
  searching: "Claude is searching",
  running: "Claude is running a command",
  drawing: "Claude is drawing",
};

const WAITING_FOR = {
  microphone: "I can't hear you yet: waiting for the microphone",
  speech: "I can't hear you yet: speech is still loading",
  agent: "waiting for your agent",
} as const;

const CANT_HEAR = {
  speech_gone: "Speech has stopped. Hang up and start again.",
  silent: "Your microphone is sending sound, but speech hears no words in it.",
} as const;

const LOST_MICROPHONE = new Set<State["microphone"]>(["refused", "missing", "failed", "lost"]);

/** What is said while speech can't hear is lost, so that is said from the start. */
const gettingReady = (need: keyof typeof WAITING_FOR, long: boolean): Pick<Face, "hint"> => {
  if (long) return { hint: WAITING_FOR[need] };
  return need === "agent" ? {} : { hint: "I can't hear you yet" };
};

/**
 * The one status the call bar shows, from what the page knows and what the app last said. The app
 * decides whose turn it is; only what the app can't see is decided here: the call is over, the
 * line is lost, or the microphone is gone.
 */
export function face(state: State, now: number): Face {
  const plain = (kind: Kind, words: string): Face => ({ kind, words, chime: false });
  if (state.call === "ended") return plain("ended", "That's a wrap");
  if (state.line !== "open") return plain("lost", "Lost the line. Redialling…");
  if (LOST_MICROPHONE.has(state.microphone)) return plain("nomic", "No microphone");
  const turn = state.turn;
  if (turn === null) return plain("ready", "Getting ready…");
  const status = turn.status;
  switch (status.state) {
    case "getting_ready":
      return {
        ...plain("ready", "Getting ready…"),
        ...gettingReady(status.waiting_for, now - turn.since >= NAMES_AFTER_MS),
      };
    case "go_ahead":
      return { kind: "go", words: "Go ahead, I'm listening", chime: turn.times === 1 };
    case "hearing":
      return plain("hearing", "Hearing you");
    case "working": {
      const long = now - turn.since;
      const seconds = Math.floor(long / 1_000);
      return {
        ...plain("working", WORK[status.what]),
        ...(long >= COUNTS_AFTER_MS ? { seconds } : {}),
        ...(long >= MAY_TALK_AFTER_MS ? { hint: "You can still talk" } : {}),
      };
    }
    case "talking":
      return {
        ...plain("talking", "Claude is talking"),
        ...(turn.times <= CUT_IN_HINT_TIMES ? { hint: "talk any time to cut in" } : {}),
      };
    case "cant_hear":
      return { ...plain("cant", "I can't hear any words"), hint: CANT_HEAR[status.why] };
    case "muted":
      return plain("muted", "You're muted");
  }
}
