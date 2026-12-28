import { createContext, useCallback, useContext, useEffect, useMemo, useState, type ReactNode } from "react";
import { useReadyApp } from "../../app/AppContext";
import { toBackendError } from "../../lib/backend";
import type { Destination, LiveStatus, PlatformInfo } from "../../lib/types";
import { whileVisible } from "../../lib/visible";

interface LiveApi {
  status: LiveStatus | null;
  destinations: Destination[] | null;
  platforms: PlatformInfo[];
  busy: boolean;
  error: string | null;
  /** Destinations that could not start in the last Go Live, others still went live. */
  failures: [string, string][];
  setDestinations(d: Destination[]): void;
  goLive(ids?: string[]): Promise<void>;
  endLive(ids?: string[]): Promise<void>;
  clearMessages(): void;
}

const Ctx = createContext<LiveApi | null>(null);

const running = (s: string) => s === "connecting" || s === "live" || s === "reconnecting";

/** Destinations and live state shared by the top bar and the Destinations/Analytics pages. */
export function LiveProvider({ children }: { children: ReactNode }) {
  const { backend, engine } = useReadyApp();
  const [status, setStatus] = useState<LiveStatus | null>(null);
  const [destinations, setDestinations] = useState<Destination[] | null>(null);
  const [platforms, setPlatforms] = useState<PlatformInfo[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [failures, setFailures] = useState<[string, string][]>([]);

  useEffect(() => {
    backend.listDestinations().then(setDestinations).catch((e) => setError(toBackendError(e).message));
    backend.listPlatforms().then(setPlatforms).catch(() => {});
    backend.getLiveStatus().then(setStatus).catch(() => {});
  }, [backend]);

  // Poll once a second while any destination is part of the session.
  const polling = !!status?.destinations.length;
  useEffect(() => {
    if (!polling) return;
    return whileVisible(() => {
      backend
        .getLiveStatus()
        .then((s) => {
          setStatus(s);
          if (!s.destinations.some((d) => running(d.stats.state))) {
            const reasons = s.destinations.flatMap((d) => (d.stats.state === "stopped" && d.stats.error ? [`${d.name}: ${d.stats.error}`] : []));
            if (reasons.length) setError(reasons.join(" · "));
          }
        })
        .catch(() => {});
    }, 1000);
  }, [polling, backend]);

  const goLive = useCallback(
    async (ids?: string[]) => {
      if (engine.state !== "ready") return;
      setBusy(true);
      setError(null);
      try {
        const r = await backend.goLive(ids);
        setStatus(r.status);
        setFailures(r.failures);
      } catch (e) {
        setError(toBackendError(e).message);
      } finally {
        setBusy(false);
      }
    },
    [backend, engine.state],
  );

  const endLive = useCallback(
    async (ids?: string[]) => {
      setBusy(true);
      try {
        setStatus(await backend.endLive(ids));
        if (!ids) setFailures([]);
      } catch (e) {
        setError(toBackendError(e).message);
      } finally {
        setBusy(false);
      }
    },
    [backend],
  );

  const value = useMemo<LiveApi>(
    () => ({ status, destinations, platforms, busy, error, failures, setDestinations, goLive, endLive, clearMessages: () => (setError(null), setFailures([])) }),
    [status, destinations, platforms, busy, error, failures, goLive, endLive],
  );
  return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
}

export function useLive(): LiveApi {
  const v = useContext(Ctx);
  if (!v) throw new Error("useLive outside LiveProvider");
  return v;
}

export function isRunning(state: string) {
  return running(state);
}
