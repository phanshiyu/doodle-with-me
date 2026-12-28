import { Excalidraw, MainMenu } from "@excalidraw/excalidraw";
import "@excalidraw/excalidraw/index.css";
import type { ExcalidrawImperativeAPI } from "@excalidraw/excalidraw/types";
import { useEffect, useRef, useState } from "react";
import type { Link } from "../link/link";
import type { Player } from "../player/player";
import type { Store } from "../store/store";
import { Board } from "./board";
import "./canvas.css";
import "./theme.css";
import { agentCursor, type Cursor } from "./cursor";
import { View } from "./view";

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

/** The colour of the empty board. In the dark theme Excalidraw turns it round. */
const PAPER = "#fffdf7";

export function Canvas({ link, player, store, onReady }: Props) {
  const [api, setApi] = useState<ExcalidrawImperativeAPI>();
  // Excalidraw clears the board as it loads, so nothing is written before that.
  const [loaded, setLoaded] = useState(false);
  const host = useRef<HTMLDivElement>(null);
  const pointer = useRef<HTMLDivElement>(null);
  const board = useRef<Board>(undefined);
  const cursor = useRef<Cursor>(undefined);
  const view = useRef<View>(undefined);

  useEffect(() => {
    const node = pointer.current;
    const root = host.current;
    if (api === undefined || !loaded || node === null || root === null) return;
    const agent = agentCursor(node, api, store);
    const current = new Board(api, link, (point, holding) => {
      agent.aim(point, holding);
    });
    const seeing = new View(api, link, root);
    board.current = current;
    cursor.current = agent;
    view.current = seeing;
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
        const working = current.draw(pen);
        if (working !== undefined) seeing.show(working);
      }),
      link.on("message", (message) => {
        if (message.type === "board") {
          const first = current.load(message);
          if (first !== undefined) seeing.show(first);
        }
        if (message.type === "image") current.image(message.id, message.data);
        if (message.type === "look") void current.look(message.id, message.parts);
      }),
      // What changed while the line was down goes out when it's back.
      link.on("status", (status) => {
        if (status === "open") {
          current.report();
          seeing.again();
        }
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
      seeing.dispose();
      view.current = undefined;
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
        initialData={{ appState: { theme, viewBackgroundColor: PAPER } }}
        onChange={(_elements, appState) => {
          store.set({ theme: appState.theme });
          if (!appState.isLoading) setLoaded(true);
          board.current?.report();
          cursor.current?.show();
          view.current?.report();
        }}
      >
        <MainMenu>
          <MainMenu.DefaultItems.SaveAsImage />
          <MainMenu.DefaultItems.Export />
          <MainMenu.DefaultItems.LoadScene />
          <MainMenu.DefaultItems.Help />
          <MainMenu.DefaultItems.ClearCanvas />
          <MainMenu.Separator />
          <MainMenu.DefaultItems.ToggleTheme />
          <MainMenu.DefaultItems.ChangeCanvasBackground />
          <MainMenu.Separator />
          <MainMenu.ItemLink href="https://github.com/phanshiyu/doodle-with-me">doodle-with-me</MainMenu.ItemLink>
          <MainMenu.ItemLink href="https://github.com/excalidraw/excalidraw">The board is Excalidraw</MainMenu.ItemLink>
        </MainMenu>
      </Excalidraw>
      <div className="agent-cursor" ref={pointer} hidden aria-hidden="true">
        <svg viewBox="0 0 15 21" width="15" height="21">
          <path d="M1 1v16l4.2-3.6 3 6.6 3-1.4-3-6.4 5.6-.4z" />
        </svg>
        <span>Claude</span>
      </div>
    </div>
  );
}
