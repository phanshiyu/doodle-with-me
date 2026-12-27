// The agent's cursor, drawn by the page. Excalidraw colours its own cursors from their id and dims
// them along with the board in dark mode, where this one would vanish.
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import type { Store } from "../store/store";
import type { Spot as Point } from "./board";

const GLIDE_MS = 90;
/** The name tag fades once the pen has been still this long, so that it covers nothing. */
const REST_MS = 2000;

export interface Cursor {
  aim: (point: Point, holding: boolean) => void;
  /** Call when the board scrolls or zooms, or the call changes. */
  show: () => void;
  dispose: () => void;
}

export function agentCursor(node: HTMLElement, api: ExcalidrawImperativeAPI, store: Store): Cursor {
  let target: Point | undefined;
  let at: Point | undefined;
  let frame = 0;
  let last = 0;
  let resting: ReturnType<typeof setTimeout> | undefined;

  const show = (): void => {
    const { call, joined, agentTalking } = store.get();
    node.hidden = at === undefined || !joined || call !== "open";
    node.classList.toggle("talking", agentTalking);
    if (at === undefined) return;
    const { scrollX, scrollY, zoom } = api.getAppState();
    const x = (at.x + scrollX) * zoom.value;
    const y = (at.y + scrollY) * zoom.value;
    node.style.transform = `translate(${String(x)}px, ${String(y)}px)`;
  };

  const glide = (now: number): void => {
    frame = 0;
    if (target === undefined || at === undefined) return;
    const k = 1 - Math.exp(-Math.min(50, now - last) / GLIDE_MS);
    last = now;
    at = { x: at.x + (target.x - at.x) * k, y: at.y + (target.y - at.y) * k };
    const there = Math.hypot(target.x - at.x, target.y - at.y) < 1;
    if (there) at = target;
    show();
    if (!there) frame = requestAnimationFrame(glide);
  };

  return {
    show,
    aim(point, holding) {
      clearTimeout(resting);
      node.classList.remove("resting");
      resting = setTimeout(() => {
        node.classList.add("resting");
      }, REST_MS);
      target = point;
      // While it drags a corner the cursor is on the corner, not chasing it.
      if (holding || at === undefined) {
        at = point;
        show();
      } else if (frame === 0) {
        last = performance.now();
        frame = requestAnimationFrame(glide);
      }
    },
    dispose() {
      clearTimeout(resting);
      cancelAnimationFrame(frame);
      node.hidden = true;
    },
  };
}
