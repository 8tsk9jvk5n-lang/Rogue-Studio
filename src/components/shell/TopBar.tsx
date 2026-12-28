import { Circle, Mic, Radio } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { toBackendError } from "../../lib/backend";
import { resolutionLabel } from "../../lib/format";
import { formatDuration, useRecording } from "../../features/recordings/useRecording";
import { isRunning, useLive } from "../../features/live/LiveContext";
import type { UiMode, VoiceStatus } from "../../lib/types";
import { Badge, Button, Dialog, Segmented, Select, StatusDot } from "../ui";
import { whileVisible } from "../../lib/visible";


/** Shows that voice commands are listening (the microphone is in use). */
function VoiceIndicator() {
  const { backend, navigate } = useReadyApp();
  const [status, setStatus] = useState<VoiceStatus | null>(null);
  useEffect(() => {
    let alive = true;
    backend.getVoice().then(
      (v) => alive && setStatus(v.status),
      () => {},
    );
    const off = backend.onVoiceStatus((s) => setStatus(s));
    return () => {
      alive = false;
      off();
    };
  }, [backend]);
  if (!status || status.state === "off") return null;
  const listening = status.state === "listening";
  const label = listening ? (status.talking ? "Listening now" : "Voice on") : status.state === "error" ? "Voice error" : "Voice paused";
  return (
    <button type="button" className="shrink-0" title={status.message || label} aria-label={`${label}. Open voice settings`} onClick={() => navigate("automation")}>
      <Badge className="whitespace-nowrap" tone={listening ? (status.talking ? "accent" : "success") : status.state === "error" ? "danger" : "warning"}>
        <Mic size={12} />
        {label}
      </Badge>
    </button>
  );
}

export function TopBar() {
  const { settings, state, activeProfile, engine, setActiveProfile, updateSettings } = useReadyApp();
  const live = useLive();
  const [confirmEnd, setConfirmEnd] = useState(false);
  const [now, setNow] = useState(() => Date.now());
  const v = activeProfile?.settings.video;
  const rec = useRecording();
  const [error, setError] = useState<string | null>(null);
  const engineReady = engine.state === "ready";
  const running = live.status?.destinations.filter((d) => isRunning(d.stats.state)) ?? [];
  const onAir = running.length > 0;
  const enabledCount = live.destinations?.filter((d) => d.enabled).length ?? 0;
  const liveProblem = live.error ?? (live.failures.length ? live.failures.map(([n, e]) => `${n}: ${e}`).join(" · ") : null);
  const goLiveBlocked = !engineReady
    ? "Going live needs the media engine."
    : live.destinations && live.destinations.length === 0
      ? "Add a destination first."
      : enabledCount === 0
        ? "Switch on at least one destination."
        : null;

  useEffect(() => {
    if (!onAir) return;
    return whileVisible(() => setNow(Date.now()), 1000);
  }, [onAir]);

  async function run(fn: () => Promise<unknown>) {
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  return (
    <header className="flex h-14 shrink-0 items-center gap-4 border-b border-line bg-panel px-5">
      {v && (
        <p className="shrink-0 whitespace-nowrap font-mono text-xs text-muted" aria-label="Active output format">
          {resolutionLabel(v.outputWidth, v.outputHeight)} · {v.fps} fps
        </p>
      )}
      {(error ?? rec.error ?? liveProblem) && (
        <p role="alert" className="min-w-0 truncate text-xs text-danger" title={error ?? rec.error ?? liveProblem ?? undefined}>
          {error ?? rec.error ?? liveProblem}
        </p>
      )}
      <div className="ml-auto flex shrink-0 items-center gap-3">
        <VoiceIndicator />
        <Badge className="shrink-0 whitespace-nowrap" tone={engineReady ? "success" : engine.state === "initializing" ? "neutral" : "warning"}>
          <StatusDot tone={engineReady ? "success" : engine.state === "initializing" ? "neutral" : "warning"} />
          {engineReady ? engine.engineName : engine.state === "initializing" ? "Engine starting…" : "No media engine"}
        </Badge>

        <label className="flex items-center gap-2 text-xs text-muted">
          Profile
          <Select
            aria-label="Active profile"
            className="h-8 w-44 text-xs"
            value={activeProfile?.id ?? ""}
            onChange={(e) => run(() => setActiveProfile(e.target.value))}
            options={state.profiles.map((p) => ({ value: p.id, label: p.name }))}
          />
        </label>

        <Segmented<UiMode>
          label="Interface mode"
          value={settings.uiMode}
          onChange={(v) => run(() => updateSettings({ uiMode: v }))}
          options={[
            { value: "beginner", label: "Beginner" },
            { value: "professional", label: "Pro" },
          ]}
        />

        <div className="flex shrink-0 items-center gap-2 whitespace-nowrap border-l border-line pl-3">
          <button
            type="button"
            disabled={!rec.ready || rec.busy}
            onClick={rec.recording ? rec.stop : rec.start}
            title={rec.error ?? rec.warning ?? (rec.ready ? undefined : "Recording needs the media engine.")}
            aria-label={rec.recording ? "Stop recording" : "Record"}
            className={
              rec.recording
                ? "inline-flex h-8 items-center gap-1.5 rounded-md bg-danger/15 px-3 font-mono text-xs font-medium text-danger tabular-nums"
                : "inline-flex h-8 items-center gap-1.5 rounded-md border border-line-strong px-3 text-xs font-medium text-fg hover:border-faint disabled:text-faint"
            }
          >
            <Circle className={rec.recording ? "size-3.5 fill-danger" : "size-3.5"} aria-hidden />
            {rec.recording ? formatDuration(rec.stats?.durationMs ?? 0) : "Record"}
          </button>
          {onAir ? (
            <button
              type="button"
              onClick={() => setConfirmEnd(true)}
              aria-label="End stream"
              title={running.map((d) => `${d.name}: ${d.stats.state}`).join("\n")}
              className="inline-flex h-8 items-center gap-1.5 rounded-md bg-danger px-3 font-mono text-xs font-semibold text-white tabular-nums hover:bg-danger/85"
            >
              <Radio className="size-3.5" aria-hidden />
              LIVE {formatDuration(live.status?.sessionStartedAt ? Math.max(0, now - live.status.sessionStartedAt) : 0)}
              <span className="font-sans font-normal opacity-80">
                · {running.filter((d) => d.stats.state === "live").length}/{running.length}
              </span>
            </button>
          ) : (
            <button
              type="button"
              disabled={!!goLiveBlocked || live.busy}
              title={goLiveBlocked ?? `Go live on ${enabledCount} destination${enabledCount === 1 ? "" : "s"}`}
              onClick={() => void live.goLive()}
              aria-describedby={goLiveBlocked ? "go-live-blocked" : undefined}
              className="inline-flex h-8 items-center gap-1.5 rounded-md bg-accent px-3 text-xs font-semibold text-white hover:bg-accent-bright disabled:bg-accent/30 disabled:text-white/60"
            >
              <Radio className="size-3.5" aria-hidden /> {live.busy ? "Connecting…" : "Go Live"}
            </button>
          )}
          {goLiveBlocked && !onAir && (
            <span id="go-live-blocked" className="sr-only">
              {goLiveBlocked}
            </span>
          )}
        </div>
      </div>
      <Dialog
        open={confirmEnd}
        title="End the stream?"
        onClose={() => setConfirmEnd(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirmEnd(false)}>
              Keep streaming
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                setConfirmEnd(false);
                void live.endLive();
              }}
            >
              End stream
            </Button>
          </>
        }
      >
        <p>This stops the stream on {running.map((d) => d.name).join(", ")}. To stop only one, use the Destinations page.</p>
      </Dialog>
    </header>
  );
}
