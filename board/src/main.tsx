import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { CallBar } from "./call-bar/CallBar";
import { Canvas } from "./canvas/Canvas";
import { Link } from "./link/link";
import { Microphone } from "./microphone/microphone";
import { Player } from "./player/player";
import { Store } from "./store/store";

const scheme = location.protocol === "https:" ? "wss:" : "ws:";
const link = new Link(`${scheme}//${location.host}/call`);
const store = new Store({
  theme: matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light",
});
const player = new Player(link, store);
const microphone = new Microphone(link, store);

const dress = (): void => {
  document.documentElement.dataset["theme"] = store.get().theme;
};
store.subscribe(dress);
dress();

link.on("status", (line) => {
  store.set(line === "moved" ? { line, call: "ended" } : { line });
  // The app may have been restarted or the tab forgotten: say again that somebody is here.
  if (line === "open" && store.get().joined) {
    link.send({ type: "join" });
    if (store.get().muted) link.send({ type: "mute", on: true });
  }
});

link.on("message", (message) => {
  if (message.type === "caption") store.caption(message.who, message.text);
  if (message.type === "doing") store.set({ doing: message.what });
  // The line goes when the voice starts, and with the call.
  if (message.type === "say" || message.type === "call") store.set({ doing: null });
  if (message.type !== "call") return;
  const since = message.state === "open" ? (store.get().since ?? Date.now()) : undefined;
  store.set({ call: message.state, since });
  if (message.state === "ended") link.close();
});

// Connect only once the board can take what the app sends first.
const connect = (): void => {
  link.connect();
};

const root = document.getElementById("root");
if (root === null) throw new Error("The page has no #root.");
createRoot(root).render(
  <StrictMode>
    <Canvas link={link} player={player} store={store} onReady={connect} />
    <CallBar link={link} microphone={microphone} player={player} store={store} />
  </StrictMode>,
);
