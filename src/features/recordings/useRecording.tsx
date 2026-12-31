import { createContext, useCallback, useContext, useEffect, useRef, useState, type ReactNode } from "react";
import { useReadyApp } from "../../app/AppContext";
import { toBackendError } from "../../lib/backend";
import type { RecordingStats } from "../../lib/types";
import { whileVisible } from "../../lib/visible";

function useRecordingState() {
  const { backend, engine, activeProfile } = useReadyApp();
  const [stats, setStats] = useState<RecordingStats | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [warning, setWarning] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  // Goes up when a recording starts or ends, for lists of recordings.
  const [changes, setChanges] = useState(0);
  const changed = useCallback(() => setChanges((n) => n + 1), []);
  const recording = stats?.state === "recording";

  useEffect(() => {
    if (engine.state === "ready") backend.getRecordingStatus().then(setStats).catch(() => {});
  }, [backend, engine.state]);

  // Another folder or format: what went wrong with the last one is over.
  const settings = JSON.stringify(activeProfile?.settings.recording);
  useEffect(() => setError(null), [settings]);

  useEffect(() => {
    if (!recording) return;
    return whileVisible(() => {
      backend
        .getRecordingStatus()
        .then((s) => {
          setStats(s);
          if (s.state === "stopped") {
            setError(s.error ?? "Recording stopped unexpectedly.");
            changed();
          }
        })
        .catch(() => {});
    }, 1000);
  }, [recording, backend, changed]);

  const start = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await backend.startRecording();
      setWarning(r.warning);
      setStats(await backend.getRecordingStatus());
      changed();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }, [backend, changed]);

  const stop = useCallback(async () => {
    setBusy(true);
    try {
      await backend.stopRecording();
      setStats(await backend.getRecordingStatus());
      setWarning(null);
      changed();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }, [backend, changed]);

  return { changes, stats, recording, error, warning, busy, start, stop, ready: engine.state === "ready" && engine.capabilities.recording };
}

const Ctx = createContext<ReturnType<typeof useRecordingState> | null>(null);

/** One recording state for the whole window; polls once a second while recording. */
export function RecordingProvider({ children }: { children: ReactNode }) {
  return <Ctx.Provider value={useRecordingState()}>{children}</Ctx.Provider>;
}

/** Recording with start and stop. `onChange` runs when a recording starts or ends. */
export function useRecording(onChange?: () => void) {
  const rec = useContext(Ctx);
  if (!rec) throw new Error("useRecording outside RecordingProvider");
  const seen = useRef(rec.changes);
  useEffect(() => {
    if (seen.current === rec.changes) return;
    seen.current = rec.changes;
    onChange?.();
  }, [rec.changes, onChange]);
  return rec;
}

export function formatDuration(ms: number) {
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return `${h > 0 ? `${h}:` : ""}${String(m).padStart(h > 0 ? 2 : 1, "0")}:${String(s % 60).padStart(2, "0")}`;
}
