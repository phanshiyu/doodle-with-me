import { decodeVoice, encodeMicrophone, parseToPage, type ToApp, type ToPage, type Voice } from "../protocol";

/** `moved`: another tab has the call now, so this one stops dialling. */
export type Status = "connecting" | "open" | "lost" | "moved";

/** The close code the app uses for that. */
const MOVED = 4001;

interface Events {
  message: ToPage;
  voice: Voice;
  status: Status;
}

type Listeners = { [K in keyof Events]: Set<(value: Events[K]) => void> };

/** The one socket to the app. Messages are handed out as they arrive, in order. */
export class Link {
  readonly #url: string;
  readonly #listeners: Listeners = { message: new Set(), voice: new Set(), status: new Set() };
  #socket: WebSocket | undefined;
  #retry: ReturnType<typeof setTimeout> | undefined;
  #delay = 500;
  #closed = false;

  constructor(url: string) {
    this.#url = url;
  }

  on<K extends keyof Events>(event: K, listener: (value: Events[K]) => void): () => void {
    const set: Set<(value: Events[K]) => void> = this.#listeners[event];
    set.add(listener);
    return () => {
      set.delete(listener);
    };
  }

  connect(): void {
    if (this.#closed || this.#socket !== undefined) return;
    this.#emit("status", "connecting");
    const socket = new WebSocket(this.#url);
    socket.binaryType = "arraybuffer";
    socket.addEventListener("open", () => {
      this.#delay = 500;
      this.#emit("status", "open");
    });
    socket.addEventListener("message", (event: MessageEvent<unknown>) => {
      this.#receive(event.data);
    });
    socket.addEventListener("close", (event) => {
      this.#socket = undefined;
      if (this.#closed) return;
      if (event.code === MOVED) {
        this.#closed = true;
        this.#emit("status", "moved");
        return;
      }
      this.#emit("status", "lost");
      this.#retry = setTimeout(() => {
        this.connect();
      }, this.#delay);
      this.#delay = Math.min(this.#delay * 2, 5000);
    });
    this.#socket = socket;
  }

  /** Sends if the line is up, and says whether it did. */
  send(message: ToApp): boolean {
    return this.#write(JSON.stringify(message));
  }

  sendSound(samples: Int16Array): void {
    this.#write(encodeMicrophone(samples));
  }

  close(): void {
    this.#closed = true;
    clearTimeout(this.#retry);
    this.#socket?.close();
  }

  #write(data: string | ArrayBuffer): boolean {
    if (this.#socket?.readyState !== WebSocket.OPEN) return false;
    this.#socket.send(data);
    return true;
  }

  #receive(data: unknown): void {
    if (data instanceof ArrayBuffer) {
      const voice = decodeVoice(data);
      if (voice !== undefined) this.#emit("voice", voice);
      return;
    }
    if (typeof data !== "string") return;
    let value: unknown;
    try {
      value = JSON.parse(data);
    } catch {
      console.warn("The app sent something that isn't JSON.");
      return;
    }
    const message = parseToPage(value);
    // The content stays out of the log: it can hold the words of the call.
    if (message === undefined) console.warn("The app sent a message the page doesn't know.");
    else this.#emit("message", message);
  }

  #emit<K extends keyof Events>(event: K, value: Events[K]): void {
    const set: Set<(value: Events[K]) => void> = this.#listeners[event];
    for (const listener of set) listener(value);
  }
}
