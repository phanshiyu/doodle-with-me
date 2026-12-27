import { Excalidraw } from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import { useEffect, useRef, useState } from "react";
import type { Link } from "../link/link";
import type { Player } from "../player/player";
import type { Store } from "../store/store";
import { Board } from "./board";
import "./canvas.css";
import { agentCursor, type Cursor } from "./cursor";

declare global {
  interface Window {
    EXCALIDRAW_ASSET_PATH?: string;
  }
}

// Fonts come from the app, never from a CDN.
window.EXCALIDRAW_ASSET_PATH = "/";

interface Props {
  link: Link;
  player: Player;
  store: Store;
  /** Called once the board can take what the app sends. */
  onReady: () => void;
}

export function Canvas({ link, player, store, onReady }: Props) {
  const [api, setApi] = useState<ExcalidrawImperativeAPI>();
  // Excalidraw clears the board as it loads, so nothing is written before that.
  const [loaded, setLoaded] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  const pointer = useRef<HTMLDivElement>(null);
  const board = useRef<Board>(undefined);
  const cursor = useRef<Cursor>(undefined);

  useEffect(() => {
    const node = pointer.current;
    if (api === undefined || !loaded || node === null) return;
    const agent = agentCursor(node, api, store);
    const current = new Board(api, link, (point, holding) => {
      agent.aim(point, holding);
    });
    board.current = current;
    cursor.current = agent;
    let joined = store.get().joined;
    let disposed = false;
    const stops = [
      store.subscribe(() => {
        agent.show();
        // The panel had the focus. Give it back to the board, so its keys work.
        if (store.get().joined && !joined) {
          requestAnimationFrame(() => {
            host.current?.querySelector<HTMLElement>(".excalidraw-container")?.focus();
          });
        }
        joined = store.get().joined;
      }),
      player.onPen((pen) => {
        current.draw(pen);
        if (pen.type === "finish") bringIntoView(api, pen.stroke.shape);
      }),
      link.on("message", (message) => {
        if (message.type === "board") current.load(message);
      }),
      // What changed while the line was down goes out when it's back.
      link.on("status", (status) => {
        if (status === "open") current.report();
      }),
    ];
    // Labels are measured once, so the font should be there first.
    void document.fonts
      .load("28px Excalifont")
      .catch(() => [])
      .then(() => {
        if (!disposed) onReady();
      });
    return () => {
      disposed = true;
      for (const stop of stops) stop();
      agent.dispose();
      current.dispose();
      board.current = undefined;
      cursor.current = undefined;
    };
  }, [api, loaded, link, player, store, onReady]);

  const [theme] = useState<"light" | "dark">(() => store.get().theme);

  return (
    <div className="board" ref={host}>
      <Excalidraw
        excalidrawAPI={setApi}
        aiEnabled={false}
        initialData={{ appState: { theme } }}
        onChange={(_elements, appState) => {
          store.set({ theme: appState.theme });
          if (!appState.isLoading) setLoaded(true);
          board.current?.report();
          cursor.current?.show();
        }}
      />
      <div className="agent-cursor" ref={pointer} hidden aria-hidden="true">
        <svg viewBox="0 0 15 21" width="15" height="21">
          <path d="M1 1v16l4.2-3.6 3 6.6 3-1.4-3-6.4 5.6-.4z" />
        </svg>
        <span>Claude</span>
      </div>
    </div>
  );
}

/** Scrolls to a finished box that ended up out of sight, unless the person is in the middle of something. */
function bringIntoView(api: ExcalidrawImperativeAPI, id: string): void {
  const element = api.getSceneElements().find((candidate) => candidate.id === id);
  if (element === undefined) return;
  const { scrollX, scrollY, zoom, width, height, cursorButton } = api.getAppState();
  if (cursorButton === "down") return;
  const left = (element.x + scrollX) * zoom.value;
  const top = (element.y + scrollY) * zoom.value;
  const visible =
    left < width &&
    top < height &&
    left + element.width * zoom.value > 0 &&
    top + element.height * zoom.value > 0;
  if (!visible) api.scrollToContent(element, { animate: true });
}
