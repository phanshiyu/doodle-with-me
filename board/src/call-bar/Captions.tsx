import { useEffect } from "react";
import type { Activity } from "../protocol";
import type { Caption, Store } from "../store/store";

const STAYS_MS = 8000;

const DOING: Record<Activity, string> = {
  reading: "Claude is reading files",
  searching: "Claude is searching",
  running: "Claude is running a command",
  thinking: "Claude is thinking",
};

export function Captions({
  store,
  captions,
  doing,
}: {
  store: Store;
  captions: readonly Caption[];
  doing: Activity | null;
}) {
  return (
    <div className="captions" role="log" aria-label="Captions">
      {captions.map((caption) => (
        <Line key={caption.id} store={store} caption={caption} />
      ))}
      {doing === null ? null : <p className="doing">{DOING[doing]}</p>}
    </div>
  );
}

function Line({ store, caption }: { store: Store; caption: Caption }) {
  useEffect(() => {
    const timer = setTimeout(() => {
      store.uncaption(caption.id);
    }, STAYS_MS);
    return () => {
      clearTimeout(timer);
    };
  }, [store, caption.id]);
  return (
    <p>
      <b className={caption.who}>{caption.who === "you" ? "You" : "Claude"}</b>
      {caption.text}
    </p>
  );
}
