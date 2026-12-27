import { useEffect, useRef } from "react";
import type { State } from "../store/store";

interface Props {
  microphone: State["microphone"];
  onJoin: () => void;
  onLook: () => void;
}

const PROBLEM: Partial<Record<State["microphone"], string>> = {
  refused:
    "No microphone, no call. Click the icon at the left of the address bar, allow the microphone, then press Join again.",
  missing: "Your computer isn't offering a microphone. Plug one in, or pick one in the system's sound settings, then press Join again.",
};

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
        {PROBLEM[microphone]}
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
