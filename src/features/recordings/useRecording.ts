import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { toBackendError } from "../../lib/backend";
import type { RecordingStats } from "../../lib/types";
import { whileVisible } from "../../lib/visible";

/** Recording state with start/stop; polls once a second while recording. */
export function useRecording(onChange?: () => void) {
  const { backend, engine } = useReadyApp();
  const [stats, setStats] = useState<RecordingStats | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [warning, setWarning] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const recording = stats?.state === "recording";

  useEffect(() => {
    if (engine.state === "ready") backend.getRecordingStatus().then(setStats).catch(() => {});
  }, [backend, engine.state]);

  useEffect(() => {
    if (!recording) return;
    return whileVisible(() => {
      backend
        .getRecordingStatus()
        .then((s) => {
          setStats(s);
          if (s.state === "stopped") {
            setError(s.error ?? "Recording stopped unexpectedly.");
            onChange?.();
          }
        })
        .catch(() => {});
    }, 1000);
  }, [recording, backend, onChange]);

  const start = useCallback(async () => {
    setBusy(true);
    setError(null);
    try {
      const r = await backend.startRecording();
      setWarning(r.warning);
      setStats(await backend.getRecordingStatus());
      onChange?.();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }, [backend, onChange]);

  const stop = useCallback(async () => {
    setBusy(true);
    try {
      await backend.stopRecording();
      setStats(await backend.getRecordingStatus());
      setWarning(null);
      onChange?.();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }, [backend, onChange]);

  return { stats, recording, error, warning, busy, start, stop, ready: engine.state === "ready" && engine.capabilities.recording };
}

export function formatDuration(ms: number) {
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return `${h > 0 ? `${h}:` : ""}${String(m).padStart(h > 0 ? 2 : 1, "0")}:${String(s % 60).padStart(2, "0")}`;
}
