import { useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react";
import type { Link } from "../link/link";
import type { Microphone } from "../microphone/microphone";
import type { Player } from "../player/player";
import type { State, Store } from "../store/store";
import { Captions } from "./Captions";
import { CHIME_MS, Chime } from "./chime";
import { JoinPanel } from "./JoinPanel";
import { problem } from "./problems";
import { face, type Face } from "./turn";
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
  const chime = useMemo(() => new Chime(), []);

  const join = (): void => {
    player.unlock();
    chime.unlock();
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
    chime.unlock();
    void microphone.start();
  };

  // However the call ends, the microphone and the voice stop with it.
  useEffect(() => {
    if (!ended) return;
    microphone.stop();
    player.close();
    chime.close();
  }, [ended, microphone, player, chime]);

  return (
    <>
      {asking && <JoinPanel microphone={state.microphone} onJoin={join} onLook={look} />}
      <div className="dock">
        <Captions store={store} captions={state.captions} />
        {/* The panel says it all until it's answered. */}
        <div className="call" role="group" aria-label="Call" hidden={asking}>
          {ended ? (
            <span role="status">
              {state.line === "moved"
                ? "The call moved to another tab. You can close this one."
                : "That's a wrap. You can close this tab."}
            </span>
          ) : (
            <Live
              state={state}
              chime={chime}
              microphone={microphone}
              onJoin={join}
              onReconnect={reconnect}
              onMute={mute}
              onHangUp={hangUp}
            />
          )}
        </div>
      </div>
    </>
  );
}

interface LiveProps {
  state: State;
  chime: Chime;
  microphone: Microphone;
  onJoin: () => void;
  onReconnect: () => void;
  onMute: () => void;
  onHangUp: () => void;
}

function Live({ state, chime, microphone, onJoin, onReconnect, onMute, onHangUp }: LiveProps) {
  const now = useNow();
  const shown = face(state, now);
  useChime(shown, state.turn?.at, state.youTalking, chime, microphone);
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
      <Turn shown={shown} />
      <Time since={state.since} />
      <Voice name="You" who="you" talking={state.youTalking && !state.muted && shown.kind !== "ready"} />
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

/** The one status: whose turn it is. Read out politely; the counting seconds are not. */
function Turn({ shown }: { shown: Face }) {
  return (
    <div className={`turn ${shown.kind}`} role="status" aria-live="polite">
      <span className="mark" aria-hidden="true" />
      <span className="say">
        <span className="words">
          {shown.words}
          {shown.seconds !== undefined && (
            <span className="seconds" aria-hidden="true">
              {" "}
              {shown.seconds} s
            </span>
          )}
        </span>
        {shown.hint !== undefined && <span className="hint">{shown.hint}</span>}
      </span>
    </div>
  );
}

/** The time, for what counts seconds. */
function useNow(): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const timer = setInterval(() => {
      setNow(Date.now());
    }, 250);
    return () => {
      clearInterval(timer);
    };
  }, []);
  return now;
}

/**
 * The first time it is the person's turn: a soft sound, and the microphone held quiet while it
 * plays. Somebody who is already talking doesn't need it, and would lose a word to it.
 */
function useChime(
  shown: Face,
  at: number | undefined,
  talking: boolean,
  chime: Chime,
  microphone: Microphone,
): void {
  const last = useRef<number | undefined>(undefined);
  useEffect(() => {
    if (!shown.chime || at === undefined || last.current === at) return;
    last.current = at;
    if (talking) return;
    if (chime.play()) microphone.hush(CHIME_MS + 150);
  }, [shown.chime, at, talking, chime, microphone]);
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
