import { CaptureUpdateAction, Excalidraw } from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";
import type { Collaborator, ExcalidrawImperativeAPI, SocketId } from "@excalidraw/excalidraw/types";
import { useEffect, useRef, useState } from "react";
import type { Link } from "../link/link";
import type { Player } from "../player/player";
import type { Store } from "../store/store";
import { Board, type Point } from "./board";
import "./canvas.css";

declare global {
  interface Window {
    EXCALIDRAW_ASSET_PATH?: string;
  }
}

// Fonts come from the app, never from a CDN.
window.EXCALIDRAW_ASSET_PATH = "/";

const AGENT = { background: "#d0bfff", stroke: "#4c8a0b" };
const GLIDE_MS = 90;

interface Props {
  link: Link;
  player: Player;
  store: Store;
  /** Called once the board can take what the app sends. */
  onReady: () => void;
}

// Excalidraw types socket ids as its own kind of string.
const isSocketId = (id: string): id is SocketId => id !== "";

/** Shows the agent's cursor, gliding to where the pen is wanted. */
function agentCursor(api: ExcalidrawImperativeAPI, store: Store) {
  let target: Point | undefined;
  let at: Point | undefined;
  let frame = 0;
  let last = 0;
  // Excalidraw picks a cursor's colour from its id. This one matches the concept film.
  const id = "claude";

  const show = (): void => {
    const { call, joined, agentTalking } = store.get();
    const collaborators = new Map<SocketId, Collaborator>();
    if (at !== undefined && joined && call === "open" && isSocketId(id)) {
      collaborators.set(id, {
        id,
        username: "Claude",
        color: AGENT,
        pointer: { ...at, tool: "pointer" },
        isInCall: true,
        isSpeaking: agentTalking,
      });
    }
    api.updateScene({ collaborators, captureUpdate: CaptureUpdateAction.NEVER });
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
    aim(point: Point, holding: boolean): void {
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
    dispose(): void {
      cancelAnimationFrame(frame);
    },
  };
}

export function Canvas({ link, player, store, onReady }: Props) {
  const [api, setApi] = useState<ExcalidrawImperativeAPI>();
  const board = useRef<Board>(undefined);

  useEffect(() => {
    if (api === undefined) return;
    const cursor = agentCursor(api, store);
    const current = new Board(api, link, (point, holding) => {
      cursor.aim(point, holding);
    });
    board.current = current;
    let seen = "";
    const stops = [
      store.subscribe(() => {
        const { call, joined, agentTalking } = store.get();
        const next = `${call} ${String(joined)} ${String(agentTalking)}`;
        if (next !== seen) cursor.show();
        seen = next;
      }),
      player.onPen((pen) => {
        current.draw(pen);
        if (pen.type === "finish") bringIntoView(api, pen.stroke.shape);
      }),
      link.on("message", (message) => {
        if (message.type === "board") current.load(message.shapes);
      }),
      // What changed while the line was down goes out when it's back.
      link.on("status", (status) => {
        if (status === "open") current.report();
      }),
    ];
    onReady();
    return () => {
      for (const stop of stops) stop();
      cursor.dispose();
      current.dispose();
      board.current = undefined;
    };
  }, [api, link, player, store, onReady]);

  const [theme] = useState<"light" | "dark">(() => store.get().theme);

  return (
    <div className="board">
      <Excalidraw
        excalidrawAPI={setApi}
        isCollaborating
        aiEnabled={false}
        initialData={{ appState: { theme } }}
        onChange={(_elements, appState) => {
          store.set({ theme: appState.theme });
          board.current?.report();
        }}
      />
    </div>
  );
}

/** Scrolls to a finished box that ended up out of sight. */
function bringIntoView(api: ExcalidrawImperativeAPI, id: string): void {
  const element = api.getSceneElements().find((candidate) => candidate.id === id);
  if (element === undefined) return;
  const { scrollX, scrollY, zoom, width, height } = api.getAppState();
  const left = (element.x + scrollX) * zoom.value;
  const top = (element.y + scrollY) * zoom.value;
  const visible = left < width && top < height && left + element.width * zoom.value > 0 && top + element.height * zoom.value > 0;
  if (!visible) api.scrollToContent(element, { animate: true });
}
