/** How long the soft sound lasts, and so how long the microphone is held quiet for it. */
export const CHIME_MS = 260;

/** A short soft two-note sound for the first time it is the person's turn. Never speech. */
export class Chime {
  #context: AudioContext | undefined;

  /** Makes the sound card ready. Call from a click, as the browser wants. */
  unlock(): void {
    try {
      this.#context ??= new AudioContext();
      void this.#context.resume();
    } catch {
      // No sound card, or the browser says no: the call bar still says it in words.
      this.#context = undefined;
    }
  }

  /** Plays it once, and lets the sound card go. Says whether there was a sound. */
  play(): boolean {
    const context = this.#context;
    if (context?.state !== "running") return false;
    const start = context.currentTime;
    const gain = context.createGain();
    gain.gain.setValueAtTime(0.0001, start);
    gain.gain.exponentialRampToValueAtTime(0.06, start + 0.03);
    gain.gain.exponentialRampToValueAtTime(0.0001, start + CHIME_MS / 1_000);
    gain.connect(context.destination);
    const tone = context.createOscillator();
    tone.type = "sine";
    tone.frequency.setValueAtTime(587, start);
    tone.frequency.setValueAtTime(784, start + 0.11);
    tone.connect(gain);
    tone.start(start);
    tone.stop(start + CHIME_MS / 1_000);
    tone.onended = (): void => {
      this.close();
    };
    return true;
  }

  close(): void {
    const context = this.#context;
    this.#context = undefined;
    void context?.close();
  }
}
