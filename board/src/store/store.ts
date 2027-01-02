import type { CallState, Status as Told, Who } from "../protocol";

export interface Caption {
  id: number;
  who: Who;
  text: string;
}

/** What the app says about whose turn it is. The call bar reads it from here. */
export type Status = Turn["status"];
export type Activity = Extract<Status, { state: "working" }>["what"];

/** What the app last said about whose turn it is, and when the page got it. */
export interface Turn {
  status: Told;
  times: number;
  at: number;
  /** When this stretch began: the same kind of state, told again or changed in its details. */
  since: number;
}

export interface State {
  line: "connecting" | "open" | "lost" | "moved";
  call: CallState;
  joined: boolean;
  microphone: "off" | "asking" | "on" | "refused" | "missing" | "failed" | "lost";
  muted: boolean;
  youTalking: boolean;
  agentTalking: boolean;
  since: number | undefined;
  captions: readonly Caption[];
  /** Whose turn it is. Null until the app has said. */
  turn: Turn | null;
  theme: "light" | "dark";
}

const START: State = {
  line: "connecting",
  call: "waiting",
  joined: false,
  microphone: "off",
  muted: false,
  youTalking: false,
  agentTalking: false,
  since: undefined,
  captions: [],
  turn: null,
  theme: "light",
};

/** What the page knows right now. */
export class Store {
  #state: State;
  #next = 0;
  readonly #listeners = new Set<() => void>();

  constructor(initial: Partial<State> = {}) {
    this.#state = { ...START, ...initial };
  }

  readonly get = (): State => this.#state;

  readonly subscribe = (listener: () => void): (() => void) => {
    this.#listeners.add(listener);
    return () => {
      this.#listeners.delete(listener);
    };
  };

  set(change: Partial<State>): void {
    const keys = Object.keys(START).filter((key): key is keyof State => key in change);
    if (keys.every((key) => Object.is(change[key], this.#state[key]))) return;
    this.#state = { ...this.#state, ...change };
    for (const listener of this.#listeners) listener();
  }

  /** The newest line of each speaker, newest last. */
  caption(who: Who, text: string): void {
    const others = this.#state.captions.filter((caption) => caption.who !== who);
    this.set({ captions: [...others, { id: ++this.#next, who, text }] });
  }

  /** The app says whose turn it is. Seconds of work, or of getting ready, count from its first word. */
  takeTurn(status: Told, times: number, now: number): void {
    const before = this.#state.turn;
    const since = before?.status.state === status.state ? before.since : now;
    this.set({ turn: { status, times, at: now, since } });
  }

  uncaption(id: number): void {
    this.set({ captions: this.#state.captions.filter((caption) => caption.id !== id) });
  }
}
