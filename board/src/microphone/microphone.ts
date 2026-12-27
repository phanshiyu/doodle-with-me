import type { Link } from "../link/link";
import type { Store } from "../store/store";
import workletUrl from "./worklet.ts?worker&url";

/** Loudness above which the call bar shows that you're talking. It decides nothing else. */
const TALKING = 0.02;
const TALK_HOLD_MS = 300;

export class Microphone {
  readonly #link: Link;
  readonly #store: Store;
  #stream: MediaStream | undefined;
  #context: AudioContext | undefined;
  #heardAt = 0;
  #generation = 0;

  constructor(link: Link, store: Store) {
    this.#link = link;
    this.#store = store;
  }

  /** Asks for the microphone and starts sending. Call from a click. Says whether it worked. */
  async start(): Promise<boolean> {
    this.stop();
    const generation = this.#generation;
    this.#store.set({ microphone: "asking" });
    const context = new AudioContext();
    this.#context = context;
    try {
      const stream = await navigator.mediaDevices.getUserMedia({
        audio: { echoCancellation: true, noiseSuppression: true, autoGainControl: true, channelCount: 1 },
      });
      if (generation !== this.#generation) {
        for (const track of stream.getTracks()) track.stop();
        return false;
      }
      this.#stream = stream;
      await context.audioWorklet.addModule(workletUrl);
      await context.resume();
      const capture = new AudioWorkletNode(context, "capture", { numberOfOutputs: 0 });
      capture.port.addEventListener("message", (event: MessageEvent<unknown>) => {
        if (event.data instanceof Int16Array) this.#send(event.data);
      });
      capture.port.start();
      context.createMediaStreamSource(stream).connect(capture);
    } catch (error) {
      if (generation !== this.#generation) return false;
      this.stop();
      const refused = error instanceof DOMException && error.name === "NotAllowedError";
      this.#store.set({ microphone: refused ? "refused" : "missing" });
      return false;
    }
    this.#store.set({ microphone: "on" });
    this.mute(this.#store.get().muted);
    return true;
  }

  /** Muted sound still goes out, as silence, so the app's count of time keeps running. */
  mute(on: boolean): void {
    for (const track of this.#stream?.getAudioTracks() ?? []) track.enabled = !on;
    this.#store.set({ muted: on });
  }

  stop(): void {
    this.#generation++;
    for (const track of this.#stream?.getTracks() ?? []) track.stop();
    void this.#context?.close();
    this.#stream = undefined;
    this.#context = undefined;
    this.#store.set({ microphone: "off", youTalking: false });
  }

  #send(frame: Int16Array): void {
    this.#link.sendSound(frame);
    const power = frame.reduce((sum, sample) => sum + (sample / 32768) ** 2, 0) / frame.length;
    const now = performance.now();
    if (Math.sqrt(power) > TALKING) this.#heardAt = now;
    this.#store.set({ youTalking: this.#heardAt > 0 && now - this.#heardAt < TALK_HOLD_MS });
  }
}
