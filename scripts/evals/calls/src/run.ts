// One scripted call: the real app, a real page, a scripted agent and a scripted person. It keeps
// the record that the scores are worked out from.

import type { Browser } from "@playwright/test";

import { App, type Control } from "./app.ts";
import { type Obj, field, flag, num, obj, text } from "./json.ts";
import { Person } from "./page.ts";
import { present } from "./score.ts";
import type { Act, Call, Trace } from "./trace.ts";

export const sleep = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms));

export interface Said {
  /** The words, one piece for each stretch of speech. */
  readonly pieces: readonly string[];
  /** How the recogniser took them; false is a guess (a mumble). */
  readonly sure?: boolean;
  /** Milliseconds of quiet between the pieces. */
  readonly gap?: number;
  readonly kind?: Act["kind"];
  readonly wants?: string;
  /** The person waits to be answered. */
  readonly answer?: boolean;
  /** Milliseconds each piece is spoken for. */
  readonly length?: number;
}

export class Run {
  /** The app, when this test is the agent. In a live call the agent starts it. */
  readonly app: App | undefined;
  readonly control: Control;
  readonly person: Person;
  readonly name: string;
  private readonly t0: number;
  private readonly acts: Act[] = [];
  private readonly calls: Call[] = [];
  private ended = false;

  constructor(control: Control, app: App | undefined, person: Person, name: string, t0: number) {
    this.t0 = t0;
    this.control = control;
    this.app = app;
    this.person = person;
    this.name = name;
  }

  /** The call's clock, in ms. */
  now = (): number => Date.now() - this.t0;

  static async begin(browser: Browser, binary: string, speech: string, root: string, name: string, loadingMs = 0): Promise<Run> {
    const app = new App(binary, speech, root, name, loadingMs > 0 ? { DWM_READY_MS: String(loadingMs) } : {});
    await app.open();
    const context = await browser.newContext({ viewport: { width: 1280, height: 800 }, permissions: ["microphone"] });
    const t0 = Date.now();
    const person = new Person(await context.newPage(), () => Date.now() - t0);
    const run = new Run(app.control, app, person, name, t0);
    const started = app.tool("start", {});
    await person.join(await app.link());
    await started;
    return run;
  }

  /** A tool call of the agent, with its time. */
  async tool(name: string, args: Obj = {}): Promise<Obj> {
    const start = this.now();
    const result = (await this.app?.tool(name, args)) ?? { error: "this test is not the agent" };
    this.calls.push({ name, args, start, end: this.now(), result });
    return result;
  }

  /** `listen`, but not for ever: gives up after `ms`, as an agent does, and the app drops it. */
  async listen(ms: number): Promise<Obj | undefined> {
    const app = this.app;
    if (app === undefined) return undefined;
    const id = app.nextId();
    const start = this.now();
    let gaveUp = false;
    const timer = setTimeout(() => {
      gaveUp = true;
      app.cancel(id);
    }, ms);
    const result = await Promise.race([
      app.tool("listen", {}),
      new Promise<undefined>((done) => {
        const check = setInterval(() => {
          if (gaveUp) {
            clearInterval(check);
            done(undefined);
          }
        }, 50);
      }),
    ]);
    clearTimeout(timer);
    if (result !== undefined) this.calls.push({ name: "listen", args: {}, start, end: this.now(), result });
    return result;
  }

  /** A call somebody else made, that this test only saw. */
  record(call: Call): void {
    this.calls.push(call);
  }

  /** What the person does, noted. */
  act(act: Omit<Act, "t"> & { t?: number }): void {
    this.acts.push({ ...act, t: act.t ?? this.now() });
  }

  /** The person speaks, a piece at a time, as speech to text delivers it. */
  async speak(said: Said): Promise<void> {
    const each = said.length ?? 700;
    for (const [i, piece] of said.pieces.entries()) {
      this.control.tell({ cmd: "talking" });
      await sleep(each / 2);
      this.control.tell({ cmd: "heard", text: piece, sure: said.sure ?? true, settled: false });
      await sleep(each / 2);
      this.control.tell({ cmd: "quiet" });
      this.control.tell({ cmd: "heard", text: piece, sure: said.sure ?? true, settled: true });
      if (i < said.pieces.length - 1) await sleep(said.gap ?? 900);
    }
    this.act({
      kind: said.kind ?? "talk",
      what: said.pieces.join(" "),
      ...(said.wants === undefined ? {} : { wants: said.wants }),
      ...(said.answer === undefined ? {} : { answer: said.answer }),
    });
  }

  /** A sound that is not words: a cough. The recogniser hears nothing in it. */
  async noise(length = 400): Promise<void> {
    this.control.tell({ cmd: "talking" });
    await sleep(length);
    this.control.tell({ cmd: "quiet" });
    this.control.tell({ cmd: "heard", text: "", sure: false, settled: true });
    this.act({ kind: "noise", what: "a cough" });
  }

  /** Waits until a test of the board is true, or the time is up. */
  async until(done: () => boolean, ms: number): Promise<boolean> {
    const stop = Date.now() + ms;
    while (Date.now() < stop) {
      if (done()) return true;
      await sleep(100);
    }
    return done();
  }

  /** Whether words are on the board now. */
  has(words: string): boolean {
    return present(this.person.board(), words);
  }

  /** Whether the agent has handed a sentence to the voice, or a sound is still on its way. */
  agentBusy(quietFor = 0): boolean {
    const last = this.control.speech.filter((e) => e.ev === "speak" || e.ev === "voice").at(-1);
    return last !== undefined && Date.now() - last.at < quietFor + this.lastLength(last.sentence);
  }

  private lastLength(sentence: number): number {
    const said = this.control.speech.find((e) => e.ev === "speak" && e.sentence === sentence)?.text ?? "";
    return said.split(/\s+/u).length * 380 + 2_000;
  }

  /** The record, once the call is over. */
  trace(): Trace {
    const stops = this.person.seen
      .filter((s) => s.kind === "received" && field(s.message, "type") === "stop")
      .map((s) => ({ t: s.t, sentence: Number(field(s.message, "sentence")) }));
    const voices = this.control.speech
      .filter((e) => e.ev === "voice")
      .map((v) => {
        const spoke = this.control.speech.find((e) => e.ev === "speak" && e.sentence === v.sentence);
        return { spoken: (spoke?.at ?? v.at) - this.t0, t: v.at - this.t0, text: spoke?.text ?? "", sentence: v.sentence };
      });
    const statuses = this.person.seen.flatMap((s) => {
      if (s.kind !== "received" || field(s.message, "type") !== "status") return [];
      const status = obj(field(s.message, "status"));
      const state = text(status["state"]);
      const detail = text(status["what"] ?? status["waiting_for"] ?? status["why"]);
      return [{ t: s.t, state, detail, times: num(field(s.message, "times")) }];
    });
    const joined = this.person.seen.find((s) => s.kind === "sent" && field(s.message, "type") === "join")?.t;
    const ready = this.control.speech.find((e) => e.ev === "ready");
    return {
      name: this.name,
      statuses,
      joined,
      ready: ready === undefined ? undefined : ready.at - this.t0,
      moments: this.person.history,
      calls: this.calls,
      acts: this.acts,
      voices,
      stops,
      end: this.now(),
    };
  }

  /** Hangs up and clears everything away. */
  async finish(): Promise<void> {
    if (this.ended) return;
    this.ended = true;
    await this.person.hangUp();
    await this.person.page.context().close();
    await this.app?.close();
  }
}

export const cutIn = (result: Obj): boolean => flag(result["cut_in"]);
