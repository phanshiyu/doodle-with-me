import { useEffect, useRef } from "react";
import type { State } from "../store/store";
import { problem } from "./problems";

interface Props {
  microphone: State["microphone"];
  onJoin: () => void;
  onLook: () => void;
}

/** Who is calling, and a button. A native dialog keeps focus inside and closes on Esc. */
export function JoinPanel({ microphone, onJoin, onLook }: Props) {
  const dialog = useRef<HTMLDialogElement>(null);
  const primary = useRef<HTMLButtonElement>(null);
  useEffect(() => {
    const panel = dialog.current;
    panel?.showModal();
    primary.current?.focus();
    return () => {
      panel?.close();
    };
  }, []);

  return (
    <dialog ref={dialog} className="join" aria-labelledby="join-title" aria-describedby="join-text" onCancel={onLook}>
      <h1 id="join-title">Your agent is on the line</h1>
      <p id="join-text">
        It wants to talk and scribble. Joining turns on your microphone, and the sound stays on this
        computer.
      </p>
      <p className="problem" role="alert">
        {problem(microphone, "Join")}
      </p>
      <div className="choices">
        <button type="button" onClick={onLook}>
          Just look
        </button>
        <button type="button" ref={primary} className="primary" disabled={microphone === "asking"} onClick={onJoin}>
          {microphone === "asking" ? "Asking…" : "Join"}
        </button>
      </div>
    </dialog>
  );
}
