// What plays and what gets drawn, with time as data. Nothing here touches Web Audio.
import { strokeId, type Stroke, type ToApp, type ToPage } from "../protocol";

/** Milliseconds on the sound's clock: `now` is where new sound is placed, `heard` what has left the speaker. */
export interface Clock {
  now: number;
  heard: number;
}

export type Effect =
  | { type: "play"; sentence: number; samples: Int16Array; rate: number; at: number }
  | { type: "silence"; sentence: number }
  | { type: "level"; level: number }
  | { type: "send"; message: ToApp }
  | { type: "draw"; stroke: Stroke; pen: number }
  | { type: "finish"; stroke: Stroke }
  | { type: "drop"; stroke: Stroke }
  | { type: "speaking"; on: true; text: string }
  | { type: "speaking"; on: false };

export type Say = Extract<ToPage, { type: "say" }>;

interface Sentence {
  readonly number: number;
  readonly text: string;
  /** Samples per second of its sound. */
  readonly rate: number;
  /** It has no sound: the pen works alone. */
  readonly silent: boolean;
  /** A drawing finished without a word: talking neither pauses nor stops it. */
  readonly kept: boolean;
  readonly strokes: readonly Stroke[];
  readonly finished: Set<string>;
  /** Sound that arrived while an earlier sentence was still playing. */
  waiting: Int16Array[];
  chunks: { at: number; length: number }[];
  done: boolean;
  startedAt: number;
  pen: number;
  reportedAt: number;
}

interface Past {
  number: number;
  played: number;
  /** The sentence's own set, so a box finished after its voice ended is counted. */
  finished: ReadonlySet<string>;
}

export const DUCKED = 0.2;
/** How far ahead new sound is placed, so it never starts in the past. */
const LEAD = 30;
const PROGRESS_EVERY = 100;
/** How much faster than the voice the pen moves to catch up after a pause. */
const CATCH_UP = 3;
const PAST_KEPT = 8;

const soundPlayed = (sentence: Sentence, heard: number): number =>
  Math.round(
    sentence.chunks.reduce((sum, c) => sum + Math.min(c.length, Math.max(0, heard - c.at)), 0),
  );

const soundEnd = (sentence: Sentence): number => {
  const last = sentence.chunks.at(-1);
  return last === undefined ? sentence.startedAt : last.at + last.length;
};

const soundOver = (sentence: Sentence, heard: number): boolean =>
  sentence.done && heard >= soundEnd(sentence);

/** Where the pen would be with nothing holding it back. Strokes may run on after the sound. */
const penTarget = (sentence: Sentence, heard: number): number => {
  const sound = soundPlayed(sentence, heard);
  return soundOver(sentence, heard) ? sound + heard - soundEnd(sentence) : sound;
};

const drawn = (sentence: Sentence): boolean =>
  sentence.strokes.every((stroke) => sentence.finished.has(strokeId(stroke)));

export class Timeline {
  #current: Sentence | undefined;
  #queue: Sentence[] = [];
  /** Sentences whose voice ended while the pen was paused. */
  #trailing: Sentence[] = [];
  #past: Past[] = [];
  #ducked = false;
  #stoppedThrough = -1;
  #lastSaid = -1;
  #tail = 0;
  #tickedAt = 0;

  /** True while there's anything left to play or draw. */
  get busy(): boolean {
    return this.#current !== undefined || this.#trailing.length > 0;
  }

  say(message: Say, clock: Clock): Effect[] {
    const out = this.tick(clock);
    if (message.sentence <= this.#stoppedThrough || message.sentence <= this.#lastSaid) return out;
    this.#lastSaid = message.sentence;
    this.#queue.push({
      number: message.sentence,
      text: message.text,
      rate: message.rate,
      silent: message.length_ms === 0,
      kept: message.kept === true,
      strokes: message.strokes,
      finished: new Set(),
      waiting: [],
      chunks: [],
      done: false,
      startedAt: clock.now,
      pen: 0,
      reportedAt: clock.now,
    });
    this.#next(clock, out);
    return out;
  }

  sound(number: number, samples: Int16Array, clock: Clock): Effect[] {
    const out = this.tick(clock);
    if (samples.length === 0) return out;
    if (this.#current?.number === number) {
      if (!this.#current.done) this.#place(this.#current, samples, clock, out);
    } else {
      const queued = this.#queue.find((sentence) => sentence.number === number);
      if (queued !== undefined && !queued.done) queued.waiting.push(samples);
    }
    return out;
  }

  sayDone(number: number, clock: Clock): Effect[] {
    const out = this.tick(clock);
    const sentence =
      this.#current?.number === number
        ? this.#current
        : this.#queue.find((queued) => queued.number === number);
    if (sentence !== undefined) sentence.done = true;
    return [...out, ...this.tick(clock)];
  }

  duck(clock: Clock): Effect[] {
    const out = this.tick(clock);
    this.#ducked = true;
    out.push({ type: "level", level: DUCKED });
    return out;
  }

  resume(clock: Clock): Effect[] {
    const out = this.tick(clock);
    this.#ducked = false;
    out.push({ type: "level", level: 1 });
    return out;
  }

  /**
   * Stops `number` and everything before it. Nothing of those plays or draws again. Kept drawings
   * are left alone, unless `kept`: then only they are stopped.
   */
  stop(number: number, clock: Clock, kept = false): Effect[] {
    if (!kept) this.#stoppedThrough = Math.max(this.#stoppedThrough, number);
    if (!kept) this.#ducked = false;
    const out: Effect[] = kept ? [] : [{ type: "level", level: 1 }];
    const stopped = (sentence: Sentence): boolean => sentence.number <= number && sentence.kept === kept;
    let answer: Past = this.#past.find((past) => past.number === number) ?? {
      number,
      played: 0,
      finished: new Set(),
    };
    // What the kept drawings it stops had finished: the app says what is left of them.
    const finishedOfKept = new Set<string>();
    const current = this.#current;
    // The newest first: each takes back what the one before it left.
    for (const sentence of [...(current === undefined ? [] : [current]), ...this.#trailing.toReversed()]) {
      if (!stopped(sentence)) continue;
      const report = {
        number: sentence.number,
        played: soundPlayed(sentence, clock.heard),
        finished: sentence.finished,
      };
      if (kept) for (const id of sentence.finished) finishedOfKept.add(id);
      else if (sentence.number === number) answer = report;
      // An earlier sentence cut short gets one last, exact progress report.
      else out.push(this.#progress(report));
      this.#cut(sentence, out);
    }
    this.#trailing = this.#trailing.filter((sentence) => !stopped(sentence));
    this.#queue = this.#queue.filter((sentence) => !stopped(sentence));
    out.push({
      type: "send",
      message: {
        type: "stopped",
        sentence: number,
        played_ms: kept ? 0 : answer.played,
        finished: kept ? [...finishedOfKept] : [...answer.finished],
      },
    });
    if (current !== undefined && stopped(current)) {
      this.#current = undefined;
      this.#tail = clock.now;
      out.push({ type: "speaking", on: false });
      this.#next(clock, out);
    }
    return out;
  }

  /** Drops everything without telling the app: the line is gone, or the call is over. */
  reset(): Effect[] {
    const out: Effect[] = [{ type: "level", level: 1 }];
    if (this.#current !== undefined) {
      this.#cut(this.#current, out);
      out.push({ type: "speaking", on: false });
    }
    for (const sentence of this.#trailing.toReversed()) this.#cut(sentence, out);
    this.#current = undefined;
    this.#trailing = [];
    this.#queue = [];
    this.#ducked = false;
    // Nothing placed is left to wait for.
    this.#tail = 0;
    return out;
  }

  tick(clock: Clock): Effect[] {
    const out: Effect[] = [];
    const step = Math.max(0, clock.now - this.#tickedAt) * CATCH_UP;
    this.#tickedAt = clock.now;

    for (const sentence of this.#trailing) this.#draw(sentence, step, clock, out);
    this.#trailing = this.#trailing.filter((sentence) => !drawn(sentence));

    const current = this.#current;
    if (current === undefined) return out;
    this.#draw(current, step, clock, out);

    if (soundOver(current, clock.heard) && ((this.#ducked && !current.kept) || drawn(current))) {
      out.push({ type: "send", message: { type: "played", sentence: current.number } });
      out.push({ type: "speaking", on: false });
      this.#remember(current, clock);
      if (!drawn(current)) this.#trailing.push(current);
      this.#current = undefined;
      this.#next(clock, out);
    } else if (clock.now - current.reportedAt >= PROGRESS_EVERY) {
      current.reportedAt = clock.now;
      out.push(
        this.#progress({
          number: current.number,
          played: soundPlayed(current, clock.heard),
          finished: current.finished,
        }),
      );
    }
    return out;
  }

  #progress(report: Past): Effect {
    return {
      type: "send",
      message: {
        type: "progress",
        sentence: report.number,
        played_ms: report.played,
        finished: [...report.finished],
      },
    };
  }

  #remember(sentence: Sentence, clock: Clock): void {
    this.#past.push({
      number: sentence.number,
      played: soundPlayed(sentence, clock.heard),
      finished: sentence.finished,
    });
    this.#past = this.#past.slice(-PAST_KEPT);
  }

  #next(clock: Clock, out: Effect[]): void {
    if (this.#current !== undefined) return;
    const sentence = this.#queue.shift();
    if (sentence === undefined) return;
    this.#current = sentence;
    sentence.startedAt = Math.max(clock.now, this.#tail);
    sentence.reportedAt = clock.now;
    if (!sentence.silent) out.push({ type: "speaking", on: true, text: sentence.text });
    for (const samples of sentence.waiting) this.#place(sentence, samples, clock, out);
    sentence.waiting = [];
    for (const stroke of sentence.strokes) out.push({ type: "draw", stroke, pen: 0 });
  }

  #place(sentence: Sentence, samples: Int16Array, clock: Clock, out: Effect[]): void {
    const at = Math.max(clock.now + LEAD, this.#tail);
    const length = (samples.length * 1000) / sentence.rate;
    sentence.chunks.push({ at, length });
    this.#tail = at + length;
    out.push({ type: "play", sentence: sentence.number, samples, rate: sentence.rate, at });
  }

  #draw(sentence: Sentence, step: number, clock: Clock, out: Effect[]): void {
    if (this.#ducked && !sentence.kept) return;
    const pen = Math.max(sentence.pen, Math.min(penTarget(sentence, clock.heard), sentence.pen + step));
    const moved = pen !== sentence.pen;
    sentence.pen = pen;
    const before = sentence.finished.size;
    for (const stroke of sentence.strokes) {
      if (sentence.finished.has(strokeId(stroke))) continue;
      // A stroke that ends at 0 waits for the first sound, like every other.
      if (pen >= stroke.end_ms && (pen > 0 || soundOver(sentence, clock.heard))) {
        sentence.finished.add(strokeId(stroke));
        out.push({ type: "finish", stroke });
      } else if (moved) {
        out.push({ type: "draw", stroke, pen });
      }
    }
    // The app counts a stroke as drawn only once it is told.
    if (sentence.finished.size > before) {
      out.push(
        this.#progress({
          number: sentence.number,
          played: soundPlayed(sentence, clock.heard),
          finished: sentence.finished,
        }),
      );
    }
  }

  #cut(sentence: Sentence, out: Effect[]): void {
    out.push({ type: "silence", sentence: sentence.number });
    // The last first, so that each goes back to what it was before.
    for (const stroke of sentence.strokes.toReversed()) {
      if (!sentence.finished.has(strokeId(stroke))) out.push({ type: "drop", stroke });
    }
  }
}
