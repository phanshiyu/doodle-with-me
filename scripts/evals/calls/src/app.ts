// The real app, started as an agent starts it, and spoken to over its stdin and stdout.

import { type ChildProcess, spawn } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, openSync, readFileSync, writeFileSync } from "node:fs";
import { createServer, type Server, type Socket } from "node:net";
import { join } from "node:path";
import process from "node:process";
import { createInterface } from "node:readline";

import { field, isObj, list, num, obj, parse, text, type Obj } from "./json.ts";

export interface SpeechEvent {
  readonly ev: string;
  readonly at: number;
  readonly sentence: number;
  readonly text: string;
}

/** The test's line to the stand-in speech process: what the person says, and what it was told. */
export class Control {
  private readonly path: string;
  private server: Server | undefined;
  private socket: Socket | undefined;
  /** Everything the speech process said, newest last. */
  readonly speech: SpeechEvent[] = [];
  private readonly listeners: ((event: SpeechEvent) => void)[] = [];

  constructor(path: string) {
    this.path = path;
  }

  get where(): string {
    return this.path;
  }

  async open(): Promise<void> {
    this.server = createServer((socket) => {
      this.socket = socket;
      let held = "";
      socket.on("data", (chunk) => {
        held += chunk.toString("utf8");
        for (let end = held.indexOf("\n"); end >= 0; end = held.indexOf("\n")) {
          const event = obj(parse(held.slice(0, end)));
          held = held.slice(end + 1);
          const seen: SpeechEvent = {
            ev: text(event["ev"]),
            at: num(event["at"]),
            sentence: num(event["sentence"]),
            text: text(event["text"]),
          };
          this.speech.push(seen);
          for (const listener of this.listeners) listener(seen);
        }
      });
      socket.on("error", () => undefined);
    });
    await new Promise<void>((done) => this.server?.listen(this.path, done));
  }

  onSpeech(listener: (event: SpeechEvent) => void): void {
    this.listeners.push(listener);
  }

  /** What the person says to the app's speech process. */
  tell(command: Obj): void {
    this.socket?.write(`${JSON.stringify(command)}\n`);
  }

  close(): void {
    this.socket?.destroy();
    this.server?.close();
  }
}

type Pending = (message: unknown) => void;

export class App {
  readonly folder: string;
  readonly control: Control;
  private child: ChildProcess | undefined;
  private waiting = new Map<number, Pending>();
  private calls = 0;
  private readonly binary: string;
  private readonly speechProgram: string;

  private readonly extra: Readonly<Record<string, string>>;

  constructor(binary: string, speechProgram: string, root: string, name: string, extra: Readonly<Record<string, string>> = {}) {
    this.extra = extra;
    this.binary = binary;
    this.speechProgram = speechProgram;
    this.folder = join(root, name);
    this.control = new Control(join(this.folder, "control"));
  }

  get speech(): readonly SpeechEvent[] {
    return this.control.speech;
  }

  private path(...parts: string[]): string {
    return join(this.folder, ...parts);
  }

  /** Starts the app. */
  async open(): Promise<void> {
    for (const sub of ["tmp", "project", "models"]) mkdirSync(this.path(sub), { recursive: true });
    const browser = this.path("browser");
    writeFileSync(browser, `#!/bin/sh\nprintf '%s\\n' "$1" > '${this.path("link")}'\n`);
    chmodSync(browser, 0o755);
    await this.control.open();
    this.child = spawn(
      this.binary,
      ["--speech", this.speechProgram, "--models", this.path("models"), "--browser", browser],
      {
        cwd: this.path("project"),
        env: {
          ...process.env,
          TMPDIR: this.path("tmp"),
          CLAUDE_CODE_SESSION_ID: `replay-${String(process.pid)}`,
          DWM_CONTROL: this.control.where,
          ...this.extra,
        },
        stdio: ["pipe", "pipe", openSync(this.path("app.log"), "a")],
      },
    );
    // A call that goes on after the app is gone must fail by itself, not end the whole run.
    this.child.stdin?.on("error", () => undefined);
    this.child.on("error", () => undefined);
    createInterface({ input: this.child.stdout ?? process.stdin }).on("line", (line) => {
      const message = parse(line);
      const id = num(field(message, "id"), -1);
      this.waiting.get(id)?.(message);
      this.waiting.delete(id);
    });
    await this.request("initialize", { protocolVersion: "2025-06-18" });
    this.child.stdin?.write('{"jsonrpc":"2.0","method":"notifications/initialized"}\n');
  }

  onSpeech(listener: (event: SpeechEvent) => void): void {
    this.control.onSpeech(listener);
  }

  tell(command: Obj): void {
    this.control.tell(command);
  }

  private request(method: string, params: Obj): Promise<unknown> {
    this.calls += 1;
    const id = this.calls;
    const line = JSON.stringify({ jsonrpc: "2.0", id, method, params });
    return new Promise((done) => {
      this.waiting.set(id, done);
      this.child?.stdin?.write(`${line}\n`);
    });
  }

  /** Tells the app that a request is not wanted any more, as an agent does when it gives up. */
  cancel(id: number): void {
    this.child?.stdin?.write(`${JSON.stringify({ jsonrpc: "2.0", method: "notifications/cancelled", params: { requestId: id } })}\n`);
    this.waiting.delete(id);
  }

  /** The id the next request will have. */
  nextId(): number {
    return this.calls + 1;
  }

  /** A tool call: the JSON it answered with, and the map under its name when there is one. */
  async tool(name: string, args: Obj): Promise<Obj> {
    const response = await this.request("tools/call", { name, arguments: args });
    const at = (n: number): string => text(field(list(field(field(response, "result"), "content"))[n], "text"));
    const first = at(0);
    const value = parse(first);
    const result: Record<string, unknown> = isObj(value) ? { ...value } : { error: first || JSON.stringify(response) };
    const [heading, map] = at(1).split(/:\n/u, 2);
    if (heading !== undefined && map !== undefined && ["map", "board_now"].includes(heading)) result[heading] = map;
    return result;
  }

  /** The link the browser was given, once there is one. */
  async link(): Promise<string> {
    for (let i = 0; i < 600; i += 1) {
      if (existsSync(this.path("link"))) return readFileSync(this.path("link"), "utf8").trim();
      await new Promise((done) => setTimeout(done, 100));
    }
    throw new Error("the app never gave a link");
  }

  /** The folder the app saves the call in. */
  saved(): string {
    return this.path("project", ".doodle-with-me");
  }

  async close(): Promise<void> {
    this.child?.stdin?.end();
    const child = this.child;
    if (child?.exitCode === null) {
      await new Promise<void>((done) => {
        const timer = setTimeout(() => {
          child.kill();
          done();
        }, 5_000);
        child.on("exit", () => {
          clearTimeout(timer);
          done();
        });
      });
    }
    this.control.close();
  }
}
