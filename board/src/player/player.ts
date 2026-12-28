// Carries out what the timeline decides, with Web Audio. The clock is the sound card's.
import type { Link } from "../link/link";
import type { Stroke, ToPage } from "../protocol";
import type { Store } from "../store/store";
import { Timeline, type Clock, type Effect } from "./timeline";

export type Pen =
  | { type: "draw"; stroke: Stroke; pen: number }
  | { type: "finish"; stroke: Stroke }
  | { type: "drop"; stroke: Stroke };

const TICK_MS = 33;

interface Sound {
  context: AudioContext;
  gain: GainNode;
  element: HTMLAudioElement;
}

export class Player {
  readonly #link: Link;
  readonly #store: Store;
  readonly #timeline = new Timeline();
  readonly #pens = new Set<(pen: Pen) => void>();
  readonly #sources = new Map<number, Set<AudioBufferSourceNode>>();
  #sound: Sound | undefined;
  #ticker: ReturnType<typeof setInterval> | undefined;
  #unlocked = false;
  #closed = false;

  constructor(link: Link, store: Store) {
    this.#link = link;
    this.#store = store;
    link.on("message", (message) => {
      this.#receive(message);
    });
    link.on("voice", ({ sentence, samples }) => {
      this.#run((clock) => this.#timeline.sound(sentence, samples, clock));
    });
    link.on("status", (status) => {
      if (status !== "open") this.hush();
    });
  }

  onPen(listener: (pen: Pen) => void): () => void {
    this.#pens.add(listener);
    return () => {
      this.#pens.delete(listener);
    };
  }

  /** Call from a click: browsers play nothing before one. */
  unlock(): void {
    if (this.#closed) return;
    this.#unlocked = true;
    this.#open();
    this.#wake();
  }

  /** The call is over: stop, and give the sound card back. */
  close(): void {
    this.hush();
    this.#closed = true;
    if (this.#sound === undefined) return;
    this.#sound.element.pause();
    this.#sound.element.srcObject = null;
    void this.#sound.context.close();
    this.#sound = undefined;
  }

  // A suspended sound card stops the clock, and `played` would never go out.
  #wake(): void {
    if (!this.#unlocked || this.#sound === undefined) return;
    const { context, element } = this.#sound;
    if (context.state !== "running" && context.state !== "closed") {
      void context.resume().catch(() => {
        console.warn("The browser would not resume the sound.");
      });
    }
    if (element.paused) {
      void element.play().catch(() => {
        console.warn("The browser would not play sound.");
      });
    }
  }

  hush(): void {
    // Nothing has played yet, so don't wake the sound card before the person clicks.
    if (this.#sound === undefined) return;
    this.#run(() => this.#timeline.reset());
  }

  #receive(message: ToPage): void {
    switch (message.type) {
      case "say":
        this.#run((clock) => this.#timeline.say(message, clock));
        break;
      case "say_done":
        this.#run((clock) => this.#timeline.sayDone(message.sentence, clock));
        break;
      case "duck":
        this.#run((clock) => this.#timeline.duck(clock));
        break;
      case "resume":
        this.#run((clock) => this.#timeline.resume(clock));
        break;
      case "stop":
        this.#run((clock) => this.#timeline.stop(message.sentence, clock));
        break;
      case "call":
        if (message.state === "ended") this.hush();
        break;
      case "board":
      case "caption":
      case "doing":
      case "look":
      case "image":
        break;
    }
  }

  // Sound goes through an <audio> element so that the browser's echo cancelling hears it.
  #open(): Sound {
    if (this.#sound !== undefined) return this.#sound;
    const context = new AudioContext();
    const gain = context.createGain();
    const out = context.createMediaStreamDestination();
    gain.connect(out);
    const element = new Audio();
    element.srcObject = out.stream;
    context.addEventListener("statechange", () => {
      this.#wake();
    });
    this.#sound = { context, gain, element };
    return this.#sound;
  }

  #clock(): Clock {
    const { context } = this.#open();
    const now = context.currentTime * 1000;
    // Safari has no outputLatency.
    const latency = "outputLatency" in context ? context.outputLatency : 0;
    return { now, heard: now - latency * 1000 };
  }

  #run(step: (clock: Clock) => Effect[]): void {
    if (this.#closed) return;
    for (const effect of step(this.#clock())) this.#apply(effect);
    if (this.#timeline.busy && this.#ticker === undefined) {
      this.#ticker = setInterval(() => {
        this.#wake();
        this.#run((clock) => this.#timeline.tick(clock));
      }, TICK_MS);
    } else if (!this.#timeline.busy) {
      clearInterval(this.#ticker);
      this.#ticker = undefined;
    }
  }

  #apply(effect: Effect): void {
    switch (effect.type) {
      case "play":
        this.#play(effect.sentence, effect.samples, effect.rate, effect.at);
        break;
      case "silence":
        for (const source of this.#sources.get(effect.sentence) ?? []) source.stop();
        this.#sources.delete(effect.sentence);
        break;
      case "level": {
        const { context, gain } = this.#open();
        gain.gain.setTargetAtTime(effect.level, context.currentTime, 0.02);
        break;
      }
      case "send":
        this.#link.send(effect.message);
        break;
      case "speaking":
        this.#store.set({ agentTalking: effect.on });
        if (effect.on && effect.text !== "") this.#store.caption("agent", effect.text);
        break;
      case "draw":
      case "finish":
      case "drop":
        for (const listener of this.#pens) listener(effect);
        break;
    }
  }

  #play(sentence: number, samples: Int16Array, rate: number, at: number): void {
    const { context, gain } = this.#open();
    const buffer = context.createBuffer(1, samples.length, rate);
    buffer.copyToChannel(Float32Array.from(samples, (sample) => sample / 32768), 0);
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.connect(gain);
    const playing = this.#sources.get(sentence) ?? new Set();
    this.#sources.set(sentence, playing.add(source));
    source.addEventListener("ended", () => {
      playing.delete(source);
      if (playing.size === 0 && this.#sources.get(sentence) === playing) this.#sources.delete(sentence);
    });
    source.start(at / 1000);
  }
}
