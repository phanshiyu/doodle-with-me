import type { Link } from "../link/link";
import type { Store } from "../store/store";
import workletUrl from "./worklet.ts?worker&url";

/** Loudness above which the call bar shows that you're talking. It decides nothing else. */
const TALKING = 0.02;
const TALK_HOLD_MS = 300;
/** What goes out is 16 kHz sound. */
const SAMPLES_PER_MS = 16;
/** The page tells the app how much sound was this loud once it has this much. */
export const REPORT_LOUD_MS = 500;

const why = (error: unknown): "refused" | "missing" | "failed" => {
  const name = error instanceof DOMException ? error.name : "";
  if (name === "NotAllowedError" || name === "SecurityError") return "refused";
  return name === "NotFoundError" ? "missing" : "failed";
};

export class Microphone {
  readonly #link: Link;
  readonly #store: Store;
  #stream: MediaStream | undefined;
  #context: AudioContext | undefined;
  #heardAt = 0;
  #hushUntil = 0;
  /** Milliseconds of sound above the mark for talking that the app hasn't been told of. */
  #loudMs = 0;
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
      this.#watch(context, stream, generation);
    } catch (error) {
      if (generation !== this.#generation) return false;
      this.stop();
      this.#store.set({ microphone: why(error) });
      return false;
    }
    this.mute(this.#store.get().muted);
    return true;
  }

  /** Says so when the microphone is unplugged, or the system takes the sound away. */
  #watch(context: AudioContext, stream: MediaStream, generation: number): void {
    const look = (): void => {
      if (generation !== this.#generation) return;
      const live = stream.getAudioTracks().every((track) => track.readyState === "live");
      const on = live && context.state === "running";
      this.#store.set(on ? { microphone: "on" } : { microphone: "lost", youTalking: false });
    };
    for (const track of stream.getAudioTracks()) {
      track.addEventListener("ended", () => {
        if (generation === this.#generation) {
          this.#store.set({ microphone: "lost", youTalking: false });
        }
      });
    }
    context.addEventListener("statechange", look);
    look();
  }

  /** For a moment the sound goes out as silence, so that a sound of the page's own is not heard as the person. */
  hush(ms: number): void {
    this.#hushUntil = performance.now() + ms;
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
    const now = performance.now();
    if (now < this.#hushUntil) {
      this.#link.sendSound(new Int16Array(frame.length));
      this.#store.set({ youTalking: false });
      return;
    }
    this.#link.sendSound(frame);
    const power = frame.reduce((sum, sample) => sum + (sample / 32768) ** 2, 0) / frame.length;
    if (Math.sqrt(power) > TALKING) {
      this.#heardAt = now;
      this.#loudMs += frame.length / SAMPLES_PER_MS;
      if (this.#loudMs >= REPORT_LOUD_MS) {
        this.#link.send({ type: "loud", ms: Math.round(this.#loudMs) });
        this.#loudMs = 0;
      }
    }
    this.#store.set({ youTalking: this.#heardAt > 0 && now - this.#heardAt < TALK_HOLD_MS });
  }
}
