import { Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Card, Notice, PageHeader, Spinner } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import { formatBytes } from "../../lib/format";
import type { SessionOutput, StreamSession } from "../../lib/types";
import { formatDuration } from "../recordings/useRecording";
import { DestinationHealth, droppedPercent } from "./DestinationHealth";
import { isRunning, useLive } from "./LiveContext";

function avgKbps(o: SessionOutput): number | null {
  const ms = (o.endedAt ?? Date.now()) - o.startedAt;
  return ms > 1000 && o.bytes > 0 ? (o.bytes * 8) / ms : null;
}

export function AnalyticsPage() {
  const { backend } = useReadyApp();
  const live = useLive();
  const [sessions, setSessions] = useState<StreamSession[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const isLive = !!live.status?.live;

  // Reload history when a session ends.
  useEffect(() => {
    backend.listStreamSessions().then(setSessions).catch((e) => setError(toBackendError(e).message));
  }, [backend, isLive]);

  const now = live.status?.destinations.filter((d) => isRunning(d.stats.state)) ?? [];

  return (
    <div className="space-y-5">
      <PageHeader title="Analytics" description="Stream health measured by Rogue Studio's own outputs: what was sent, how steadily, and where it struggled." />
      <Notice tone="info" title="Platform statistics">
        Viewer counts, followers and chat activity come from each platform's API after you sign in to it. Platform sign-in is not available yet, so this page shows only what Rogue Studio measures itself.
      </Notice>

      {now.length > 0 && (
        <Card title="Live now" description={live.status?.sessionStartedAt ? `Started ${new Date(live.status.sessionStartedAt).toLocaleTimeString()}` : undefined}>
          <div className="grid gap-4 md:grid-cols-2">
            {now.map((d) => (
              <div key={d.id}>
                <p className="mb-1 text-sm font-medium text-fg">{d.name}</p>
                <DestinationHealth live={d} />
              </div>
            ))}
          </div>
        </Card>
      )}

      {error && <Notice tone="danger" title="History unavailable">{error}</Notice>}
      {!sessions ? (
        <Spinner label="Loading history…" />
      ) : sessions.length === 0 ? (
        <Card>
          <p className="py-6 text-center text-sm text-muted">No streams yet. Each Go Live is listed here with its measurements.</p>
        </Card>
      ) : (
        <ul className="space-y-3" aria-label="Stream history">
          {sessions.map((s) => {
            const dur = (s.endedAt ?? Date.now()) - s.startedAt;
            return (
              <li key={s.id} aria-label={`Stream ${new Date(s.startedAt).toLocaleString()}`}>
                <Card
                  title={new Date(s.startedAt).toLocaleString()}
                  description={s.endedAt ? `${formatDuration(dur)} · ${s.outputs.length} destination${s.outputs.length === 1 ? "" : "s"}` : "In progress"}
                  actions={
                    s.endedAt && (
                      <Button size="sm" variant="ghost" aria-label="Delete this entry" icon={<Trash2 className="size-3.5" />} onClick={() => backend.deleteStreamSession(s.id).then(setSessions).catch((e) => setError(toBackendError(e).message))} />
                    )
                  }
                >
                  <table className="w-full text-left text-xs">
                    <thead className="text-faint">
                      <tr>
                        <th className="pb-2 font-medium">Destination</th>
                        <th className="pb-2 font-medium">Duration</th>
                        <th className="pb-2 font-medium">Sent</th>
                        <th className="pb-2 font-medium">Avg bitrate</th>
                        <th className="pb-2 font-medium">Dropped frames</th>
                        <th className="pb-2 font-medium">Reconnects</th>
                      </tr>
                    </thead>
                    <tbody className="font-mono tabular-nums">
                      {s.outputs.map((o) => {
                        const pct = droppedPercent(o.droppedFrames, o.frames);
                        const k = avgKbps(o);
                        return (
                          <tr key={o.id} className="border-t border-line align-top">
                            <td className="py-2 pr-3 font-sans text-fg">
                              {o.name}
                              {o.error && <span className="block text-danger">{o.error}</span>}
                            </td>
                            <td className="py-2 pr-3">{formatDuration((o.endedAt ?? Date.now()) - o.startedAt)}</td>
                            <td className="py-2 pr-3">{formatBytes(o.bytes)}</td>
                            <td className="py-2 pr-3">{k != null ? `${Math.round(k).toLocaleString()} kbps` : "—"}</td>
                            <td className={pct != null && pct >= 1 ? "py-2 pr-3 text-warning" : "py-2 pr-3"}>{pct == null ? "—" : `${o.droppedFrames} (${pct.toFixed(1)}%)`}</td>
                            <td className="py-2">{o.reconnects}</td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </Card>
              </li>
            );
          })}
        </ul>
      )}
    </div>
  );
}
