import { Circle, Mic, Radio } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { toBackendError } from "../../lib/backend";
import { resolutionLabel } from "../../lib/format";
import { formatDuration, useRecording } from "../../features/recordings/useRecording";
import { EndStreamDialog, useGoLive } from "../../features/live/goLive";
import { PROFILE_WAITS } from "../../features/settings/profileWaits";
import { requestSettingsTab } from "../../features/settings/settingsTab";
import type { UiMode, VoiceStatus } from "../../lib/types";
import { Badge, Segmented, Select, StatusDot } from "../ui";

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
  const { backend, settings, state, activeProfile, engine, setActiveProfile, updateSettings, navigate } = useReadyApp();
  const { live, running, lost, onAir, enabledCount, problem: liveProblem, blocked: goLiveBlocked, noPlace, onAirMs } = useGoLive();
  const [confirmEnd, setConfirmEnd] = useState(false);
  const v = activeProfile?.settings.video;
  const rec = useRecording();
  const [error, setError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);
  const engineReady = engine.state === "ready";
  async function run(fn: () => Promise<unknown>) {
    setError(null);
    setNotice(null);
    try {
      await fn();
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  return (
    <header className="flex h-14 shrink-0 items-center gap-4 border-b border-line bg-panel px-5">
      {v && (
        <button
          type="button"
          className="shrink-0 whitespace-nowrap rounded px-1.5 py-1 font-mono text-xs text-muted hover:bg-panel-2 hover:text-fg"
          aria-label="Active output format"
          title="Change the resolution or frame rate"
          onClick={() => {
            requestSettingsTab("video");
            navigate("settings");
          }}
        >
          {resolutionLabel(v.outputWidth, v.outputHeight)} · {v.fps} fps
        </button>
      )}
      {(error ?? rec.error ?? liveProblem) && (
        <p role="alert" className="min-w-0 truncate text-xs text-danger" title={error ?? rec.error ?? liveProblem ?? undefined}>
          {error ?? rec.error ?? liveProblem}
        </p>
      )}
      {notice && <p role="status" className="min-w-0 truncate text-xs text-warning" title={notice}>{notice}</p>}
      <div className="ml-auto flex shrink-0 items-center gap-3">
        <VoiceIndicator />
        <span className="shrink-0" title={engineReady ? `Media engine: ${engine.engineName}` : undefined}>
        <Badge className="whitespace-nowrap" tone={engineReady ? "success" : engine.state === "initializing" ? "neutral" : "warning"}>
          <StatusDot tone={engineReady ? "success" : engine.state === "initializing" ? "neutral" : "warning"} />
          {engineReady ? (settings.uiMode === "professional" ? engine.engineName : "Ready") : engine.state === "initializing" ? "Engine starting…" : "No media engine"}
        </Badge>
        </span>

        <label className="flex items-center gap-2 text-xs text-muted">
          Profile
          <Select
            aria-label="Active profile"
            className="h-8 w-44 text-xs"
            value={activeProfile?.id ?? ""}
            onChange={(e) =>
              run(async () => {
                await setActiveProfile(e.target.value);
                if (await backend.profileWaits()) setNotice(PROFILE_WAITS);
              })
            }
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
              title={[...running, ...lost].map((d) => `${d.name}: ${d.stats.state}`).join("\n")}
              className="inline-flex h-8 items-center gap-1.5 rounded-md bg-danger px-3 font-mono text-xs font-semibold text-white tabular-nums hover:bg-danger/85"
            >
              <Radio className="size-3.5" aria-hidden />
              LIVE {formatDuration(onAirMs)}
              <span className="font-sans font-normal opacity-80">
                · {running.filter((d) => d.stats.state === "live").length}/{running.length + lost.length}
              </span>
            </button>
          ) : noPlace ? (
            <button
              type="button"
              title={goLiveBlocked ?? undefined}
              onClick={() => navigate("destinations")}
              className="inline-flex h-8 items-center gap-1.5 rounded-md bg-accent px-3 text-xs font-semibold text-white hover:bg-accent-bright"
            >
              <Radio className="size-3.5" aria-hidden /> Set up streaming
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
          {goLiveBlocked && !onAir && !noPlace && (
            <span id="go-live-blocked" className="sr-only">
              {goLiveBlocked}
            </span>
          )}
        </div>
      </div>
      <EndStreamDialog open={confirmEnd} onClose={() => setConfirmEnd(false)} />
    </header>
  );
}
