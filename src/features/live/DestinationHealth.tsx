import { Share2 } from "lucide-react";
import { formatBytes } from "../../lib/format";
import type { DestinationLive } from "../../lib/types";
import { formatDuration } from "../recordings/useRecording";
import { stateBadge } from "../studio/TestStreamCard";

export function droppedPercent(dropped: number, frames: number): number | null {
  const total = dropped + frames;
  return total > 0 ? (dropped / total) * 100 : null;
}

/** Health of one destination, all from the engine's counters. */
export function DestinationHealth({ live }: { live: DestinationLive }) {
  const s = live.stats;
  const pct = droppedPercent(s.droppedFrames, s.totalFrames);
  const tone = pct == null ? "text-fg" : pct >= 5 ? "text-danger" : pct >= 1 ? "text-warning" : "text-success";
  return (
    <div className="space-y-2" aria-label={`${live.name} health`}>
      <div className="flex flex-wrap items-center gap-2">
        {stateBadge(s)}
        {live.reconnects > 0 && <span className="text-xs text-warning">{live.reconnects} reconnect{live.reconnects === 1 ? "" : "s"}</span>}
        {s.encoderShared && (
          <span className="inline-flex items-center gap-1 text-xs text-muted" title="Same settings as another destination: encoded once, uploaded to both.">
            <Share2 className="size-3" aria-hidden /> Shared encoder
          </span>
        )}
      </div>
      <dl className="grid grid-cols-4 gap-3 font-mono text-xs tabular-nums">
        <div>
          <dt className="text-faint">Bitrate</dt>
          <dd className="text-fg">{s.bitrateKbps != null ? `${Math.round(s.bitrateKbps).toLocaleString()} kbps` : "—"}</dd>
        </div>
        <div>
          <dt className="text-faint">Dropped</dt>
          <dd className={tone}>{pct == null ? "—" : `${s.droppedFrames} (${pct.toFixed(pct < 10 ? 1 : 0)}%)`}</dd>
        </div>
        <div>
          <dt className="text-faint">Uptime</dt>
          <dd className="text-fg">{s.uptimeMs != null ? formatDuration(s.uptimeMs) : "—"}</dd>
        </div>
        <div>
          <dt className="text-faint">Sent</dt>
          <dd className="text-fg">{formatBytes(s.totalBytes)}</dd>
        </div>
      </dl>
      {s.state === "stopped" && s.error && <p className="text-xs text-danger">{s.error}</p>}
    </div>
  );
}
