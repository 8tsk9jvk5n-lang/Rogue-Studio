import { useEffect, useRef, useState } from "react";
import { toBackendError } from "../../lib/backend";
import { whileVisible } from "../../lib/visible";

/**
 * Polls `fn` every `intervalMs` while the component is mounted AND the window
 * is visible. Hidden windows cost nothing: resource use is a product feature.
 */
export function usePolling<T>(fn: () => Promise<T>, intervalMs: number) {
  const [data, setData] = useState<T | null>(null);
  const [error, setError] = useState<string | null>(null);
  const fnRef = useRef(fn);
  fnRef.current = fn;

  useEffect(() => {
    let cancelled = false;
    let running = false;
    const tick = async () => {
      if (running) return; // never pile up behind a slow answer
      running = true;
      try {
        const v = await fnRef.current();
        if (!cancelled) {
          setData(v);
          setError(null);
        }
      } catch (e) {
        if (!cancelled) setError(toBackendError(e).message);
      } finally {
        running = false;
      }
    };
    if (document.visibilityState === "visible") void tick();
    const stop = whileVisible(() => void tick(), intervalMs);
    return () => {
      cancelled = true;
      stop();
    };
  }, [intervalMs]);

  return { data, error };
}
