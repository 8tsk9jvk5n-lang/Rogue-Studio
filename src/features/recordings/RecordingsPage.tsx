import { Circle, FolderOpen, History, Play, Save, Square, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, KeyValue, Notice, PageHeader } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import { formatBytes } from "../../lib/format";
import type { RecordingEntry, ReplayStatus } from "../../lib/types";
import { formatDuration, useRecording } from "./useRecording";
import { keepSame, whileVisible } from "../../lib/visible";

const SHORTCUT = navigator.userAgent.includes("Mac") ? "⌘ ⌥ R" : "Ctrl + Alt + R";

function fileName(path: string) {
  return path.split(/[\\/]/).pop() ?? path;
}

export function RecordingsPage() {
  const { backend, engine, activeProfile, info } = useReadyApp();
  const [history, setHistory] = useState<RecordingEntry[] | null>(null);
  const [replay, setReplay] = useState<ReplayStatus | null>(null);
  const [replayError, setReplayError] = useState<string | null>(null);
  const [openError, setOpenError] = useState<string | null>(null);
  const [replayBusy, setReplayBusy] = useState(false);
  const refresh = useCallback(() => {
    backend.listRecordings().then(setHistory).catch(() => setHistory([]));
  }, [backend]);
  const rec = useRecording(refresh);
  const ready = engine.state === "ready";

  useEffect(refresh, [refresh]);
  useEffect(() => {
    if (!ready) return;
    let stop = false;
    const tick = () =>
      backend
        .getReplayStatus()
        .then((s) => {
          if (stop) return;
          setReplay((prev) => {
            if (prev && s.saved.length > prev.saved.length) refresh();
            return keepSame(prev, s);
          });
        })
        .catch(() => {});
    void tick();
    const stopPolling = whileVisible(tick, 1000);
    return () => {
      stop = true;
      stopPolling();
    };
  }, [backend, ready, refresh]);

  async function replayAction(fn: () => Promise<unknown>) {
    setReplayBusy(true);
    setReplayError(null);
    try {
      await fn();
      setReplay(await backend.getReplayStatus());
    } catch (e) {
      setReplayError(toBackendError(e).message);
    } finally {
      setReplayBusy(false);
    }
  }

  const open = (h: RecordingEntry, inFolder: boolean) => {
    setOpenError(null);
    backend.openRecording(h.id, inFolder).catch((e) => {
      setOpenError(toBackendError(e).message);
      refresh();
    });
  };

  const r = activeProfile?.settings.recording;
  const folder = r?.directory ?? info.paths.defaultRecordingDir ?? "your Videos folder";

  return (
    <div>
      <PageHeader title="Recordings" description="Record to your computer (also while streaming), keep a replay buffer, and find past recordings." />
      {!ready && <Notice tone="warning" title="Recording needs the media engine" className="mb-4">Recording settings are saved and history is kept.</Notice>}
      <div className="grid grid-cols-1 gap-4 xl:grid-cols-2">
        <Card
          title={<span className="flex items-center gap-2">Recording {rec.recording ? <Badge tone="danger">● REC</Badge> : <Badge>Idle</Badge>}</span>}
          description={`Saved to ${folder} as ${r?.container === "mkv" ? "MKV" : r?.container === "mov" ? "MOV" : "MP4"} at ${((r?.videoBitrateKbps ?? 0) / 1000).toFixed(0)} Mbps, ${countTracks(r?.audioTracks ?? 1)} audio track${countTracks(r?.audioTracks ?? 1) > 1 ? "s" : ""}. Change this in Settings › Recording.`}
        >
          <div className="flex items-center gap-3">
            {rec.recording ? (
              <Button variant="danger" icon={<Square className="size-3.5" />} busy={rec.busy} onClick={rec.stop}>Stop recording</Button>
            ) : (
              <Button variant="primary" icon={<Circle className="size-3.5" />} busy={rec.busy} disabled={!rec.ready} onClick={rec.start}>Start recording</Button>
            )}
            {rec.recording && rec.stats && (
              <span className="font-mono text-sm tabular-nums">{formatDuration(rec.stats.durationMs)} · {formatBytes(rec.stats.bytes)}</span>
            )}
          </div>
          {rec.warning && <Notice tone="warning" className="mt-3">{rec.warning}</Notice>}
          {rec.error && <Notice tone="danger" title="Recording problem" className="mt-3">{rec.error}</Notice>}
          {rec.recording && rec.stats?.path && <p className="mt-3 break-all text-xs text-muted">{rec.stats.path}</p>}
        </Card>

        <Card
          title={<span className="flex items-center gap-2">Replay buffer {replay?.active ? <Badge tone="accent">Running</Badge> : <Badge>Off</Badge>}</span>}
          description={`Keeps the last ${r?.replaySeconds ?? 30} seconds in memory so you can save a moment after it happens. Shortcut: ${SHORTCUT}, also while in a game.`}
        >
          <div className="flex items-center gap-3">
            {replay?.active ? (
              <>
                <Button variant="primary" icon={<Save className="size-3.5" />} busy={replayBusy} onClick={() => replayAction(() => backend.saveReplay())}>Save replay</Button>
                <Button variant="ghost" disabled={replayBusy} onClick={() => replayAction(() => backend.stopReplayBuffer())}>Stop buffer</Button>
              </>
            ) : (
              <Button disabled={!ready} busy={replayBusy} onClick={() => replayAction(() => backend.startReplayBuffer())}>Start replay buffer</Button>
            )}
          </div>
          {replayError && <p role="alert" className="mt-3 text-sm text-danger">{replayError}</p>}
          {replay?.error && <Notice tone="danger" className="mt-3">{replay.error}</Notice>}
          {replay && replay.saved.length > 0 && (
            <p role="status" className="mt-3 text-xs text-success">Saved {fileName(replay.saved[replay.saved.length - 1])}</p>
          )}
        </Card>

        <Card title={<span className="flex items-center gap-2"><History className="size-4" /> History</span>} className="xl:col-span-2">
          {openError && <p role="alert" className="mb-2 text-sm text-danger">{openError}</p>}
          {!history ? null : history.length === 0 ? (
            <p className="text-sm text-muted">No recordings yet.</p>
          ) : (
            <ul aria-label="Recording history" className="divide-y divide-line">
              {history.map((h) => (
                <li key={h.id} className="flex items-start gap-3 py-2.5">
                  <div className="min-w-0 flex-1">
                    <p className="flex flex-wrap items-center gap-2 text-sm font-medium">
                      <span className="truncate">{fileName(h.path)}</span>
                      {h.kind === "replay" && <Badge tone="accent">Replay</Badge>}
                      {!h.endedAt && <Badge tone="danger">Recording</Badge>}
                      {!h.fileExists && <Badge tone="warning">File missing</Badge>}
                    </p>
                    <KeyValue
                      rows={[
                        ["When", new Date(h.startedAt).toLocaleString()],
                        ["Length", h.endedAt ? formatDuration(h.endedAt - h.startedAt) : "—"],
                        ["Size", formatBytes(h.bytes)],
                        ["Video", `${h.width}×${h.height} · ${h.fps} fps`],
                      ]}
                    />
                    {h.error && <p className="mt-1 text-xs text-warning">{h.error}</p>}
                    <p className="mt-1 break-all text-[11px] text-faint">{h.path}</p>
                  </div>
                  {h.endedAt && h.fileExists && (
                    <>
                      <Button size="sm" aria-label={`Play ${fileName(h.path)}`} icon={<Play className="size-3.5" />} onClick={() => open(h, false)}>Play</Button>
                      <Button size="sm" variant="ghost" aria-label={`Show ${fileName(h.path)} in its folder`} title="Show in folder" onClick={() => open(h, true)}><FolderOpen className="size-3.5" /></Button>
                    </>
                  )}
                  <Button
                    size="sm"
                    variant="ghost"
                    aria-label={`Remove ${fileName(h.path)} from history`}
                    title="Removes it from this list only; the file stays on disk."
                    disabled={!h.endedAt}
                    onClick={() => backend.removeRecording(h.id).then(setHistory)}
                  >
                    <Trash2 className="size-3.5" />
                  </Button>
                </li>
              ))}
            </ul>
          )}
        </Card>
      </div>
    </div>
  );
}

function countTracks(mask: number) {
  let n = 0;
  for (let i = 0; i < 6; i++) if (mask & (1 << i)) n++;
  return n;
}
