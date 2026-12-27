import { useEffect, useState, useSyncExternalStore } from "react";
import type { Link } from "../link/link";
import type { Microphone } from "../microphone/microphone";
import type { Player } from "../player/player";
import type { State, Store } from "../store/store";
import { Captions } from "./Captions";
import { JoinPanel } from "./JoinPanel";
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

  // However the call ends, the microphone and the voice stop with it.
  useEffect(() => {
    if (!ended) return;
    microphone.stop();
    player.hush();
  }, [ended, microphone, player]);

  return (
    <>
      <Captions store={store} captions={state.captions} />
      {asking && (
        <JoinPanel
          microphone={state.microphone}
          onJoin={join}
          onLook={() => {
            setLooking(true);
          }}
        />
      )}
      {/* The panel says it all until it's answered. */}
      <div className="call" role="group" aria-label="Call" hidden={asking}>
        <span className={`dot ${state.line === "open" && !ended ? "on" : ""}`} aria-hidden="true" />
        {ended ? (
          <span role="status">That&apos;s a wrap. You can close this tab.</span>
        ) : (
          <Live state={state} onJoin={join} onMute={mute} onHangUp={hangUp} />
        )}
      </div>
    </>
  );
}

interface LiveProps {
  state: State;
  onJoin: () => void;
  onMute: () => void;
  onHangUp: () => void;
}

function Live({ state, onJoin, onMute, onHangUp }: LiveProps) {
  if (!state.joined) {
    return (
      <>
        <span role="status">{state.line === "open" ? "Just looking." : "Dialling…"}</span>
        <button type="button" onClick={onJoin}>
          Join
        </button>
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
      <button type="button" aria-pressed={state.muted} onClick={onMute}>
        {state.muted ? "Unmute" : "Mute"}
      </button>
      <button type="button" className="hang" onClick={onHangUp}>
        Hang up
      </button>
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
