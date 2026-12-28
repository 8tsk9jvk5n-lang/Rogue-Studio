import { CircleCheck, CircleDashed, Cpu, MemoryStick, ShieldCheck, TriangleAlert } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, KeyValue, PageHeader, cx } from "../../components/ui";
import { formatBytes, formatPercent, osLabel, resolutionLabel } from "../../lib/format";
import type { HardwareInfo, OutputStats } from "../../lib/types";
import { stateBadge } from "../studio/TestStreamCard";
import { ComingUp } from "./ComingUp";
import { usePolling } from "./usePolling";

type CheckState = "done" | "todo" | "blocked" | "failed";

function ChecklistItem({ state, title, detail, action }: { state: CheckState; title: string; detail: ReactNode; action?: ReactNode }) {
  const icon = {
    done: <CircleCheck className="size-4 text-success" aria-label="Done" />,
    todo: <CircleDashed className="size-4 text-muted" aria-label="Not done" />,
    blocked: <CircleDashed className="size-4 text-faint" aria-label="Not available yet" />,
    failed: <TriangleAlert className="size-4 text-danger" aria-label="Problem" />,
  }[state];
  return (
    <li className="flex items-start gap-3 py-3 first:pt-0 last:pb-0">
      <span className="mt-0.5">{icon}</span>
      <div className="min-w-0 flex-1">
        <p className={cx("text-sm font-medium", state === "blocked" ? "text-muted" : "text-fg")}>{title}</p>
        <div className="mt-0.5 text-xs text-muted">{detail}</div>
      </div>
      {action}
    </li>
  );
}

function Meter({ label, value, percent, icon }: { label: string; value: string; percent: number | null; icon: ReactNode }) {
  const p = percent == null ? 0 : Math.min(100, Math.max(0, percent));
  const tone = p > 90 ? "bg-danger" : p > 75 ? "bg-warning" : "bg-accent";
  return (
    <div>
      <div className="mb-1.5 flex items-center justify-between text-xs">
        <span className="flex items-center gap-1.5 text-muted">
          {icon}
          {label}
        </span>
        <span className="font-mono tabular-nums text-fg">{value}</span>
      </div>
      <div className="h-1.5 overflow-hidden rounded-full bg-panel-3" role="meter" aria-label={label} aria-valuenow={percent ?? undefined} aria-valuemin={0} aria-valuemax={100}>
        {/* No transition: animating a bar would redraw the page for much of every refresh. */}
        <div className={cx("h-full rounded-full", tone)} style={{ width: `${p}%` }} />
      </div>
    </div>
  );
}

export function OverviewPage() {
  const { backend, activeProfile, engine, info, isPro, navigate } = useReadyApp();
  const { data: snap, error: snapError } = usePolling(() => backend.getSystemSnapshot(), 2000);
  const { data: output } = usePolling<OutputStats>(() => backend.getStreamStats(), 2000);
  const [hw, setHw] = useState<HardwareInfo | null>(null);
  const { selfTest, selfTestRunning: testing, runSelfTest } = useReadyApp();

  useEffect(() => {
    backend.getHardwareInfo().then(setHw).catch(() => setHw(null));
  }, [backend]);

  const v = activeProfile?.settings.video;
  const memPct = snap ? (snap.memoryUsedBytes / snap.memoryTotalBytes) * 100 : null;

  return (
    <div>
      <PageHeader
        title="Overview"
        description={
          isPro
            ? "Setup state, local resource measurements and output health."
            : "Everything Rogue Studio needs before your first stream, and how your computer is doing right now."
        }
      />
      <div className="grid grid-cols-1 items-start gap-4 xl:grid-cols-3">
        <ComingUp />
        <Card title="Setup checklist" className="xl:col-span-2">
          <ul className="divide-y divide-line">
            <ChecklistItem
              state="done"
              title={`Profile “${activeProfile?.name ?? "—"}” is active`}
              detail={v ? `${resolutionLabel(v.outputWidth, v.outputHeight)} at ${v.fps} fps output, ${resolutionLabel(v.baseWidth, v.baseHeight)} canvas.` : "—"}
              action={<Button size="sm" variant="ghost" onClick={() => navigate("settings")}>Edit</Button>}
            />
            <ChecklistItem
              state={selfTest ? (selfTest.ok ? "done" : "failed") : "todo"}
              title="Secure credential storage"
              detail={selfTest ? `${selfTest.backend}: ${selfTest.detail}` : "Stream keys and sign-in tokens are kept in your operating system's keychain, never in Rogue Studio's own files. Check that it is reachable."}
              action={
                <Button size="sm" icon={<ShieldCheck className="size-3.5" />} busy={testing} onClick={runSelfTest}>
                  {selfTest ? "Check again" : "Check"}
                </Button>
              }
            />
            <ChecklistItem
              state={engine.state === "ready" ? "done" : engine.state === "failed" ? "failed" : engine.state === "initializing" ? "todo" : "blocked"}
              title="Media engine"
              detail={
                engine.state === "notInstalled" ? engine.reason
                : engine.state === "failed" ? engine.message
                : engine.state === "initializing" ? "Starting…"
                : `${engine.engineName} · encoders: ${engine.capabilities.videoEncoders.slice(0, 3).join(", ") || "none"}`
              }
            />
            <ChecklistItem
              state={engine.state === "ready" ? "todo" : "blocked"}
              title="Camera and microphone"
              detail={engine.state === "ready" ? "Check your devices and send a test stream in Studio." : "Device setup becomes available once the media engine is running."}
              action={engine.state === "ready" ? <Button size="sm" variant="ghost" onClick={() => navigate("studio")}>Open Studio</Button> : undefined}
            />
            <ChecklistItem state="blocked" title="Streaming destinations" detail="Connect Twitch, YouTube, Kick and custom RTMP servers in Milestone 4." />
          </ul>
        </Card>

        <Card title="This computer" description="Local measurements, refreshed every 2 seconds while visible.">
          {snapError ? (
            <p className="text-sm text-danger">{snapError}</p>
          ) : (
            <div className="space-y-4">
              <Meter label="System CPU" icon={<Cpu className="size-3.5" />} percent={snap?.cpuUsagePercent ?? null} value={snap ? (snap.cpuUsagePercent == null ? "measuring…" : formatPercent(snap.cpuUsagePercent)) : "…"} />
              <Meter label="System memory" icon={<MemoryStick className="size-3.5" />} percent={memPct} value={snap ? `${formatBytes(snap.memoryUsedBytes)} / ${formatBytes(snap.memoryTotalBytes)}` : "…"} />
              <div className="flex items-center justify-between border-t border-line pt-3 text-xs">
                <span className="text-muted">Rogue Studio itself</span>
                <span className="font-mono tabular-nums">
                  {formatBytes(snap?.appMemoryBytes)}
                  {snap?.appCpuPercent != null && ` · ${formatPercent(snap.appCpuPercent)} CPU`}
                </span>
              </div>
              <p className="text-[11px] text-faint">GPU and upload measurements arrive with the media engine and outputs.</p>
            </div>
          )}
        </Card>

        <Card title="Output" description="Live bitrate, dropped frames and destination health appear here once you stream or record." className="xl:col-span-2">
          {output && output.state !== "idle" && output.state !== "stopped" ? (
            <div className="flex flex-wrap items-center gap-x-6 gap-y-2 text-sm">
              {stateBadge(output)}
              <span><span className="text-muted">Bitrate </span><span className="font-mono">{output.bitrateKbps != null ? `${Math.round(output.bitrateKbps)} kbps` : "…"}</span></span>
              <span><span className="text-muted">Dropped </span><span className="font-mono">{output.droppedFrames} / {output.totalFrames}</span></span>
              <span><span className="text-muted">Sent </span><span className="font-mono">{formatBytes(output.totalBytes)}</span></span>
            </div>
          ) : (
            <div className="flex items-center gap-3 text-sm text-muted">
              <Badge>Offline</Badge>
              No output is running. Rogue Studio shows only real measurements, so there is nothing to report yet.
            </div>
          )}
        </Card>

        <Card title="Hardware">
          {hw ? (
            <KeyValue
              rows={[
                ["System", [hw.osName ?? osLabel(info.os), hw.osVersion].filter(Boolean).join(" ")],
                ["Processor", hw.cpuBrand ?? "Unknown"],
                ["Cores", `${hw.physicalCores ?? "?"} physical · ${hw.logicalCores} logical`],
                ["Memory", formatBytes(hw.totalMemoryBytes)],
                ["Architecture", hw.arch],
              ]}
            />
          ) : (
            <p className="text-sm text-muted">Hardware information is not available on this system.</p>
          )}
          {isPro && <p className="mt-3 text-[11px] text-faint">Encoder recommendations based on detected GPUs arrive with the media engine.</p>}
        </Card>
      </div>
    </div>
  );
}
