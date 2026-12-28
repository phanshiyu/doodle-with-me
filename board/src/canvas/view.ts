// Keeps what is being drawn where it can be seen: clear of the call bar, the captions and the
// toolbar. It glides, moves no further than it must and seldom zooms, because a view that jumps
// about is tiring to follow. The person's hand always wins.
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
/** Words are not to be shown smaller than this on screen while the pen is followed. */
const READABLE_PX = 12;
/** The smallest words to keep readable; smaller ones of the person's don't hold the zoom back. */
const SMALL_WORDS = 16;
const WORDS = 20;
/** How long the person's own scroll or zoom is left alone. */
const HELD_MS = 4000;
/** An input this recent is what changed the view. */
const CAUSED_MS = 600;
/** How long the view takes to glide to a new place. */
const GLIDE_MS = 350;
/** Kept around what is being drawn when the view follows it, so that the next thing is often in
 * view already: a part of what can be seen. */
const AHEAD = 0.15;
/** When everything no longer fits, zoom out this much further, so that the zoom changes seldom. */
const ROOM_TO_GROW = 0.8;
const REPORT_AFTER_MS = 200;
/** The editor takes a moment to be where it was put. Until then a difference is ours. */
const SETTLING_MS = 100;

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
  #putAt = Number.NEGATIVE_INFINITY;
  #heldUntil = 0;
  /** The person chose the zoom themselves, so it stays theirs. */
  #theirZoom = false;
  /** While the view glides: where to, and the frame to come. */
  #glide: { to: Place; frame: number } | undefined;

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
    this.#stopGlide();
  }

  #place(): Place {
    const { scrollX, scrollY, zoom } = this.#api.getAppState();
    return { scrollX, scrollY, zoom: zoom.value };
  }

  #put({ scrollX, scrollY, zoom }: Place): void {
    if (!isZoom(zoom)) return;
    this.#seen = { scrollX, scrollY, zoom };
    this.#putAt = performance.now();
    this.#api.updateScene({ appState: { zoom: { value: zoom }, scrollX, scrollY } });
    this.report();
  }

  #glideTo(to: Place): void {
    this.#stopGlide();
    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      this.#put(to);
      return;
    }
    const from = this.#place();
    const began = performance.now();
    const step = (): void => {
      // A finger that comes down stops the view under it.
      if (this.#busy()) {
        this.#glide = undefined;
        return;
      }
      const part = Math.min(1, (performance.now() - began) / GLIDE_MS);
      const eased = 1 - (1 - part) ** 3;
      const between = (a: number, b: number): number => a + (b - a) * eased;
      this.#glide = part < 1 ? { to, frame: requestAnimationFrame(step) } : undefined;
      this.#put({
        scrollX: between(from.scrollX, to.scrollX),
        scrollY: between(from.scrollY, to.scrollY),
        zoom: between(from.zoom, to.zoom),
      });
    };
    this.#glide = { to, frame: requestAnimationFrame(step) };
  }

  #stopGlide(): void {
    if (this.#glide !== undefined) cancelAnimationFrame(this.#glide.frame);
    this.#glide = undefined;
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
    const at = performance.now();
    if (moved && at - this.#putAt > SETTLING_MS && at - this.#inputAt < CAUSED_MS) {
      if (this.#seen !== undefined && Math.abs(now.zoom - this.#seen.zoom) > 0.001) this.#theirZoom = true;
      this.#hold();
    }
    this.#seen = now;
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

  /** The nearest place at this zoom from which `area` is seen, with some room around it. */
  #nearest(area: Area, clear: Area, { scrollX, scrollY, zoom }: Place): Place {
    const along = (scroll: number, start: number, size: number, from: number, room: number): number => {
      const spare = Math.max(0, Math.min(room * AHEAD, (room - size * zoom) / 2));
      const first = (from + spare) / zoom - start;
      const last = (from + room - spare) / zoom - (start + size);
      // Too large for the room: its middle.
      return size * zoom > room ? (first + last) / 2 : Math.min(Math.max(scroll, first), last);
    };
    return {
      zoom,
      scrollX: along(scrollX, area.x, area.width, clear.x, clear.width),
      scrollY: along(scrollY, area.y, area.height, clear.y, clear.height),
    };
  }

  #sees(area: Area, clear: Area, { scrollX, scrollY, zoom }: Place): boolean {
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
    if (this.#busy()) return;
    const clear = this.#clear();
    const now = this.#glide?.to ?? this.#place();
    const floor = this.#floor();
    if (this.#sees(target, clear, now) && (this.#theirZoom || now.zoom >= floor - 0.001)) return;
    if (this.#theirZoom) {
      this.#glideTo(this.#nearest(target, clear, now));
      return;
    }
    const all = this.#everything(target) ?? target;
    const fit = this.#fit(all, clear);
    if (fit >= now.zoom && now.zoom >= floor - 0.001) {
      this.#glideTo(this.#centred(all, clear, now.zoom));
    } else if (fit >= floor) {
      this.#glideTo(this.#centred(all, clear, Math.min(1, Math.max(floor, fit * ROOM_TO_GROW))));
    } else {
      // It no longer fits at a size one can read. From here the zoom stays and the view follows.
      this.#glideTo(this.#nearest(target, clear, { ...now, zoom: floor }));
    }
  }

  dispose(): void {
    this.#stop.abort();
    clearTimeout(this.#report);
    this.#stopGlide();
  }
}
