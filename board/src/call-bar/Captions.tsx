import { useEffect } from "react";
import type { Caption, Store } from "../store/store";

const STAYS_MS = 8000;

export function Captions({ store, captions }: { store: Store; captions: readonly Caption[] }) {
  return (
    <div className="captions" role="log" aria-label="Captions">
      {captions.map((caption) => (
        <Line key={caption.id} store={store} caption={caption} />
      ))}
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
