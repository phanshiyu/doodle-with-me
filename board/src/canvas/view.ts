// Keeps what is being drawn where it can be seen: clear of the call bar, the captions and the
// toolbar, zoomed out when the drawing outgrows the screen. The person's hand always wins.
import type { ExcalidrawImperativeAPI, NormalizedZoomValue } from "@excalidraw/excalidraw/types";
import type { Link } from "../link/link";
import { pointsOf } from "./elements";

interface Place {
  scrollX: number;
  scrollY: number;
  zoom: number;
}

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
/** The smallest zoom, for a moment's look at everything. */
const WHOLE_ZOOM = 0.1;
/** Words are not to be shown smaller than this on screen while the pen is followed. */
const READABLE_PX = 12;
/** The smallest words to keep readable; smaller ones of the person's don't hold the zoom back. */
const SMALL_WORDS = 16;
const WORDS = 20;
/** How long the person's own scroll or zoom is left alone. */
const HELD_MS = 4000;
/** An input this recent is what changed the view. */
const CAUSED_MS = 600;
/** The pen has been still this long: a part is finished. Then the whole drawing is shown for this
 * long. */
const PART_MS = 1500;
const GLANCE_MS = 2500;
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
  /** Where the view was last seen, whoever put it there. */
  #seen: Place | undefined;
  #inputAt = Number.NEGATIVE_INFINITY;
  #heldUntil = 0;
  #part: ReturnType<typeof setTimeout> | undefined;
  /** While the whole drawing is being shown: the way back. */
  #glance: { back: Place; timer: ReturnType<typeof setTimeout> } | undefined;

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
    // The person's hand on the view: remembered, so that the pen lets it be.
    for (const type of ["wheel", "keydown", "pointerdown", "pointerup", "pointermove"] as const) {
      window.addEventListener(
        type,
        (event) => {
          if (event instanceof PointerEvent && event.type === "pointermove" && event.buttons === 0) return;
          this.#inputAt = performance.now();
        },
        { signal, capture: true, passive: true },
      );
    }
    host.addEventListener("wheel", () => {
      this.#hold();
    }, { signal, capture: true, passive: true });
  }

  #hold(): void {
    this.#heldUntil = performance.now() + HELD_MS;
    this.#endGlance(false);
  }

  #place(): Place {
    const { scrollX, scrollY, zoom } = this.#api.getAppState();
    return { scrollX, scrollY, zoom: zoom.value };
  }

  #moveTo({ scrollX, scrollY, zoom }: Place): void {
    if (!isZoom(zoom)) return;
    this.#seen = { scrollX, scrollY, zoom };
    this.#api.updateScene({ appState: { zoom: { value: zoom }, scrollX, scrollY } });
    this.report();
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
    const now = this.#place();
    const moved =
      this.#seen !== undefined &&
      (Math.abs(now.scrollX - this.#seen.scrollX) > 0.5 ||
        Math.abs(now.scrollY - this.#seen.scrollY) > 0.5 ||
        Math.abs(now.zoom - this.#seen.zoom) > 0.001);
    this.#seen = now;
    if (moved && performance.now() - this.#inputAt < CAUSED_MS) this.#hold();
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

  /** Whether the person has their hand on the board, or had a moment ago. */
  #busy(): boolean {
    const state = this.#api.getAppState();
    return (
      this.#touching.size > 0 ||
      state.cursorButton === "down" ||
      state.editingTextElement !== null ||
      state.multiElement !== null ||
      state.newElement !== null ||
      performance.now() < this.#heldUntil
    );
  }

  /** The room everything on the board takes, and `more`. */
  #everything(more?: Area): Area | undefined {
    const areas: Area[] = this.#api.getSceneElements().map((element) => {
      // A line or arrow may run left or up from where it starts.
      const points = "points" in element ? pointsOf(element) : [];
      const xs = points.map(([x]) => element.x + x);
      const ys = points.map(([, y]) => element.y + y);
      if (points.length === 0) return element;
      const [x, y] = [Math.min(...xs), Math.min(...ys)];
      return { x, y, width: Math.max(...xs) - x, height: Math.max(...ys) - y };
    });
    if (more !== undefined) areas.push(more);
    return areas.reduce<Area | undefined>((all, area) => {
      if (all === undefined) return { x: area.x, y: area.y, width: area.width, height: area.height };
      const x = Math.min(all.x, area.x);
      const y = Math.min(all.y, area.y);
      return {
        x,
        y,
        width: Math.max(all.x + all.width, area.x + area.width) - x,
        height: Math.max(all.y + all.height, area.y + area.height) - y,
      };
    }, undefined);
  }

  /** The zoom below which words on the board get too small to read. */
  #floor(): number {
    const sizes = this.#api
      .getSceneElements()
      .flatMap((element) => (element.type === "text" ? [Math.max(SMALL_WORDS, element.fontSize)] : []));
    return Math.min(1, READABLE_PX / (sizes.length === 0 ? WORDS : Math.min(...sizes)));
  }

  /** The zoom at which `area` fits in what is clear. */
  #fit(area: Area, clear: Area): number {
    return Math.min(
      (clear.width - 2 * MARGIN) / Math.max(1, area.width),
      (clear.height - 2 * MARGIN) / Math.max(1, area.height),
    );
  }

  #centred(area: Area, clear: Area, zoom: number): Place {
    return {
      zoom,
      scrollX: (clear.x + clear.width / 2) / zoom - (area.x + area.width / 2),
      scrollY: (clear.y + clear.height / 2) / zoom - (area.y + area.height / 2),
    };
  }

  #sees(area: Area, clear: Area): boolean {
    const { scrollX, scrollY, zoom } = this.#place();
    const left = (area.x + scrollX) * zoom;
    const top = (area.y + scrollY) * zoom;
    return (
      left >= clear.x - 1 &&
      top >= clear.y - 1 &&
      left + area.width * zoom <= clear.x + clear.width + 1 &&
      top + area.height * zoom <= clear.y + clear.height + 1
    );
  }

  /** Makes sure `target` can be seen, without making words too small to read. */
  show(target: Area): void {
    clearTimeout(this.#part);
    this.#endGlance(true);
    if (this.#busy()) return;
    const clear = this.#clear();
    const zoom = this.#place().zoom;
    const floor = this.#floor();
    if (this.#sees(target, clear) && zoom >= floor - 0.001) return;
    const all = this.#everything(target) ?? target;
    const fit = this.#fit(all, clear);
    const next = Math.max(floor, Math.min(zoom < 1 ? Math.max(zoom, floor) : 1, fit));
    // Everything in the middle if it fits, otherwise what is being drawn.
    this.#moveTo(this.#centred(fit >= next - 0.001 ? all : target, clear, next));
  }

  /** Call when the pen finishes a stroke. Once it has been still a while, the whole drawing is
   * shown for a moment, if it doesn't all fit at a readable size. */
  rest(): void {
    clearTimeout(this.#part);
    this.#part = setTimeout(() => {
      const all = this.#everything();
      const clear = this.#clear();
      if (all === undefined || this.#busy() || this.#glance !== undefined || this.#sees(all, clear)) return;
      const back = this.#place();
      const zoom = Math.max(WHOLE_ZOOM, Math.min(1, this.#fit(all, clear)));
      this.#moveTo(this.#centred(all, clear, zoom));
      this.#glance = {
        back,
        timer: setTimeout(() => {
          this.#endGlance(true);
        }, GLANCE_MS),
      };
    }, PART_MS);
  }

  #endGlance(goBack: boolean): void {
    const glance = this.#glance;
    if (glance === undefined) return;
    this.#glance = undefined;
    clearTimeout(glance.timer);
    if (goBack) this.#moveTo(glance.back);
  }

  dispose(): void {
    this.#stop.abort();
    clearTimeout(this.#report);
    clearTimeout(this.#part);
    this.#endGlance(false);
  }
}
