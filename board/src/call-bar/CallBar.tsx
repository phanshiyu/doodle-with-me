import { useEffect, useState, useSyncExternalStore } from "react";
import type { Link } from "../link/link";
import type { Microphone } from "../microphone/microphone";
import type { Player } from "../player/player";
import type { State, Store } from "../store/store";
import { Captions } from "./Captions";
import { JoinPanel } from "./JoinPanel";
import { problem } from "./problems";
import "./call-bar.css";

interface Props {
  link: Link;
  microphone: Microphone;
  player: Player;
  store: Store;
}

export function CallBar({ link, microphone, player, store }: Props) {
  const state = useSyncExternalStore(store.subscribe, store.get);
  const [looking, setLooking] = useState(false);
  const ended = state.call === "ended";
  const asking = !state.joined && !looking && !ended;

  const join = (): void => {
    player.unlock();
    void microphone.start().then((started) => {
      if (!started) return;
      store.set({ joined: true });
      link.send({ type: "join" });
      if (store.get().muted) link.send({ type: "mute", on: true });
    });
  };

  const mute = (): void => {
    const on = !store.get().muted;
    microphone.mute(on);
    link.send({ type: "mute", on });
  };

  const hangUp = (): void => {
    link.send({ type: "hang_up" });
    link.close();
    store.set({ call: "ended" });
  };

  // Closing the panel also takes back a Join that's still waiting for permission.
  const look = (): void => {
    if (store.get().microphone === "asking") microphone.stop();
    setLooking(true);
  };

  const reconnect = (): void => {
    player.unlock();
    void microphone.start();
  };

  // However the call ends, the microphone and the voice stop with it.
  useEffect(() => {
    if (!ended) return;
    microphone.stop();
    player.close();
  }, [ended, microphone, player]);

  return (
    <>
      {asking && <JoinPanel microphone={state.microphone} onJoin={join} onLook={look} />}
      <div className="dock">
        <Captions store={store} captions={state.captions} doing={state.doing} />
        {/* The panel says it all until it's answered. */}
        <div className="call" role="group" aria-label="Call" hidden={asking}>
          <span className={`dot ${state.line === "open" && !ended ? "on" : ""}`} aria-hidden="true" />
          {ended ? (
            <span role="status">
              {state.line === "moved"
                ? "The call moved to another tab. You can close this one."
                : "That's a wrap. You can close this tab."}
            </span>
          ) : (
            <Live state={state} onJoin={join} onReconnect={reconnect} onMute={mute} onHangUp={hangUp} />
          )}
        </div>
      </div>
    </>
  );
}

interface LiveProps {
  state: State;
  onJoin: () => void;
  onReconnect: () => void;
  onMute: () => void;
  onHangUp: () => void;
}

function Live({ state, onJoin, onReconnect, onMute, onHangUp }: LiveProps) {
  const trouble = problem(state.microphone, state.joined ? "Reconnect" : "Join");
  if (!state.joined) {
    return (
      <>
        <span role="status">{state.line === "open" ? "Just looking." : "Dialling…"}</span>
        <button type="button" disabled={state.microphone === "asking"} onClick={onJoin}>
          Join
        </button>
        {trouble !== undefined && (
          <p className="problem" role="alert">
            {trouble}
          </p>
        )}
      </>
    );
  }
  return (
    <>
      <Time since={state.since} />
      {state.line !== "open" && <span role="status">Lost the line. Redialling…</span>}
      {state.line === "open" && state.call === "waiting" && <span role="status">Waiting for your agent…</span>}
      <Voice name="You" who="you" talking={state.youTalking && !state.muted} />
      <Voice name="Claude" who="agent" talking={state.agentTalking} />
      <button type="button" className={state.muted ? "muted" : ""} onClick={onMute}>
        {state.muted ? "Unmute" : "Mute"}
      </button>
      <button type="button" className="hang" onClick={onHangUp}>
        Hang up
      </button>
      {trouble !== undefined && (
        <>
          <p className="problem" role="alert">
            {trouble}
          </p>
          <button type="button" onClick={onReconnect}>
            Reconnect
          </button>
        </>
      )}
    </>
  );
}

function Voice({ name, who, talking }: { name: string; who: string; talking: boolean }) {
  return (
    <span className={`voice ${who} ${talking ? "talking" : ""}`}>
      <span className="bars" aria-hidden="true">
        <i />
        <i />
        <i />
        <i />
      </span>
      {name}
      {talking && <span className="hidden"> is talking</span>}
    </span>
  );
}

function Time({ since }: { since: number | undefined }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => {
      setNow(Date.now());
    }, 500);
    return () => {
      clearInterval(timer);
    };
  }, []);
  const seconds = since === undefined ? 0 : Math.max(0, Math.floor((now - since) / 1000));
  return (
    <span className="time" role="timer">
      {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}
    </span>
  );
}
