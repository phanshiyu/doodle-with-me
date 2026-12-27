// Keeps what is being drawn where it can be seen: clear of the call bar, the captions and the
// toolbar, zoomed out when the drawing outgrows the screen. The person's hand always wins.
import type { ExcalidrawImperativeAPI, NormalizedZoomValue } from "@excalidraw/excalidraw/types";
import type { Link } from "../link/link";

export interface Area {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** On a narrow screen Excalidraw puts a column of buttons down the right edge. */
const NARROW = 730;
const SIDE = 44;
/** Room kept at the bottom for the captions, whether or not one is showing. */
const CAPTIONS = 90;
/** Under the toolbar Excalidraw writes a line of hints. */
const HINT = 36;
/** Room around the drawing when it is fitted. */
const MARGIN = 24;
const SMALLEST_ZOOM = 0.2;
const REPORT_AFTER_MS = 200;

const isZoom = (zoom: number): zoom is NormalizedZoomValue => zoom >= 0.1 && zoom <= 30;

export class View {
  readonly #api: ExcalidrawImperativeAPI;
  readonly #link: Link;
  readonly #host: HTMLElement;
  /** Fingers and buttons that are down on the board. */
  readonly #touching = new Set<number>();
  readonly #stop = new AbortController();
  #report: ReturnType<typeof setTimeout> | undefined;
  #sent = "";

  constructor(api: ExcalidrawImperativeAPI, link: Link, host: HTMLElement) {
    this.#api = api;
    this.#link = link;
    this.#host = host;
    const { signal } = this.#stop;
    host.addEventListener("pointerdown", (event) => this.#touching.add(event.pointerId), { signal, capture: true });
    for (const type of ["pointerup", "pointercancel"] as const) {
      window.addEventListener(type, (event) => this.#touching.delete(event.pointerId), { signal, capture: true });
    }
    window.addEventListener("resize", () => {
      this.report();
    }, { signal });
  }

  /** The part of the screen nothing covers, in screen pixels from the board's corner. */
  #clear(): Area {
    const { width, height } = this.#api.getAppState();
    const toolbar = this.#host.querySelector(".App-toolbar")?.getBoundingClientRect();
    const dock = document.querySelector(".dock .call:not([hidden])")?.getBoundingClientRect();
    // The toolbar is at the top, or on a phone sometimes at the bottom.
    const top = toolbar !== undefined && toolbar.top < height / 2 ? toolbar.bottom + HINT : 0;
    let bottom = height;
    if (dock !== undefined) bottom = Math.min(bottom, dock.top - CAPTIONS);
    if (toolbar !== undefined && toolbar.top >= height / 2) bottom = Math.min(bottom, toolbar.top);
    return { x: 0, y: top, width: width < NARROW ? width - SIDE : width, height: Math.max(120, bottom - top) };
  }

  /** Call when the board scrolls, zooms or changes size. */
  report(): void {
    this.#report ??= setTimeout(() => {
      this.#report = undefined;
      const clear = this.#clear();
      const { scrollX, scrollY, zoom } = this.#api.getAppState();
      // While another file is being opened the editor has no place to speak of.
      if (![scrollX, scrollY, zoom.value, clear.width, clear.height].every(Number.isFinite)) return;
      const message = {
        type: "view" as const,
        x: Math.round(clear.x / zoom.value - scrollX),
        y: Math.round(clear.y / zoom.value - scrollY),
        width: Math.round(clear.width / zoom.value),
        height: Math.round(clear.height / zoom.value),
      };
      const text = JSON.stringify(message);
      if (text !== this.#sent && this.#link.send(message)) this.#sent = text;
    }, REPORT_AFTER_MS);
  }

  /** The app has heard nothing over a new line. */
  again(): void {
    this.#sent = "";
    this.report();
  }

  /** Makes sure `target` can be seen. */
  show(target: Area): void {
    const state = this.#api.getAppState();
    if (this.#touching.size > 0 || state.cursorButton === "down") return;
    const clear = this.#clear();
    const zoom = state.zoom.value;
    const left = (target.x + state.scrollX) * zoom;
    const top = (target.y + state.scrollY) * zoom;
    const inside =
      left >= clear.x - 1 &&
      top >= clear.y - 1 &&
      left + target.width * zoom <= clear.x + clear.width + 1 &&
      top + target.height * zoom <= clear.y + clear.height + 1;
    if (inside) return;
    const all = this.#api.getSceneElements().reduce<Area>((area, element) => {
      const xs = [area.x, area.x + area.width, element.x, element.x + element.width];
      const ys = [area.y, area.y + area.height, element.y, element.y + element.height];
      const [x, y] = [Math.min(...xs), Math.min(...ys)];
      return { x, y, width: Math.max(...xs) - x, height: Math.max(...ys) - y };
    }, target);
    const fit = Math.min(
      zoom < 1 ? zoom : 1,
      (clear.width - 2 * MARGIN) / Math.max(1, all.width),
      (clear.height - 2 * MARGIN) / Math.max(1, all.height),
    );
    const next = Math.max(SMALLEST_ZOOM, fit);
    if (!isZoom(next)) return;
    // Everything in the middle if it fits, otherwise what is being drawn.
    const on = fit >= SMALLEST_ZOOM ? all : target;
    this.#api.updateScene({
      appState: {
        zoom: { value: next },
        scrollX: (clear.x + clear.width / 2) / next - (on.x + on.width / 2),
        scrollY: (clear.y + clear.height / 2) / next - (on.y + on.height / 2),
      },
    });
    this.report();
  }

  dispose(): void {
    this.#stop.abort();
    clearTimeout(this.#report);
  }
}
