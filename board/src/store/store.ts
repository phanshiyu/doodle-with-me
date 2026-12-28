import type { Activity, CallState, Who } from "../protocol";

/** The call bar may not reach for the protocol itself. */
export type { Activity };

export interface Caption {
  id: number;
  who: Who;
  text: string;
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
  /** What the agent is busy with while nothing is being said. */
  doing: Activity | null;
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
  doing: null,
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

  uncaption(id: number): void {
    this.set({ captions: this.#state.captions.filter((caption) => caption.id !== id) });
  }
}
