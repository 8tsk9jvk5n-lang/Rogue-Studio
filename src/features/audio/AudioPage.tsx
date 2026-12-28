import { Mic, Music, Volume2, VolumeX } from "lucide-react";
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Card, Notice, PageHeader, Select, Spinner, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { AudioLevel, AudioProps, Monitoring, SceneItem, ScenesState } from "../../lib/types";
import { keepSame, whileVisible } from "../../lib/visible";

const METER_FLOOR = -60;
const LEVEL_POLL_MS = 66; // ~15 updates per second while visible

const hasAudio = (i: SceneItem) => i.source.kind === "microphone" || i.source.kind === "desktopAudio" || i.source.kind === "mediaFile" || i.source.kind === "applicationAudio";
const db = (v: number | null | undefined) => (v == null || !Number.isFinite(v) ? -Infinity : v);
/** Fixed zones on the -60..0 dB scale: green to -20 dB (66.7%), amber to -9 dB (85%), red above. */
const ZONES =
  "linear-gradient(to right, var(--color-success) 0%, var(--color-success) 66.7%, var(--color-warning) 66.7%, var(--color-warning) 85%, var(--color-danger) 85%)";
const pct = (v: number) => (v === -Infinity ? 0 : Math.max(0, Math.min(100, ((v - METER_FLOOR) / -METER_FLOOR) * 100)));

/** Current meter readings, outside React state: 15 updates a second redraw the meters, not the page. */
class Levels {
  private now = new Map<string, AudioLevel>();
  private listeners = new Set<() => void>();
  set(ls: AudioLevel[]) {
    this.now = new Map(ls.map((l) => [l.id, keepSame(this.now.get(l.id), l) ?? l]));
    this.listeners.forEach((f) => f());
  }
  get = (id: string) => this.now.get(id);
  subscribe = (f: () => void) => {
    this.listeners.add(f);
    return () => void this.listeners.delete(f);
  };
}

const useLevel = (levels: Levels, id: string) => useSyncExternalStore(levels.subscribe, () => levels.get(id));

function Peak({ levels, item }: { levels: Levels; item: SceneItem }) {
  const peak = Math.max(...(useLevel(levels, item.id)?.peakDb ?? []).map(db), -Infinity);
  return (
    <span className="w-14 text-right font-mono text-xs tabular-nums" aria-label={`${item.name} level`}>
      {peak === -Infinity ? "—" : `${peak.toFixed(0)} dB`}
    </span>
  );
}

/**
 * Horizontal meter: filled to the average level, a tick at the peak. Only
 * transforms change, so the browser moves layers instead of laying out and
 * painting again.
 */
function Meter({ levels, id }: { levels: Levels; id: string }) {
  const level = useLevel(levels, id);
  const channels = level?.peakDb.length ? level.peakDb.length : 2;
  return (
    <div className="space-y-1" aria-hidden>
      {Array.from({ length: channels }, (_, c) => {
        const mag = db(level?.magnitudeDb[c]);
        const peak = db(level?.peakDb[c]);
        const clipping = peak >= -0.5;
        return (
          <div key={c} className="relative h-2 overflow-hidden rounded-sm bg-panel-3">
            <div className={cx("absolute inset-0", level?.muted && "bg-faint")} style={{ backgroundImage: level?.muted ? undefined : ZONES }} />
            {/* Covers what's above the level, so colours stay tied to dB values. */}
            <div className="absolute inset-0 origin-right bg-panel-3 will-change-transform" style={{ transform: `scaleX(${1 - pct(mag) / 100})` }} />
            <div className="absolute inset-0 will-change-transform" style={{ transform: `translateX(${pct(peak)}%)`, opacity: peak === -Infinity ? 0 : 1 }}>
              <div className={cx("absolute inset-y-0 -left-px w-0.5", clipping ? "bg-danger" : "bg-fg/80")} />
            </div>
          </div>
        );
      })}
    </div>
  );
}

function ChannelStrip({ item, levels, onChange, isPro }: { item: SceneItem; levels: Levels; onChange: (a: AudioProps) => void; isPro: boolean }) {
  const [vol, setVol] = useState(item.audio.volumeDb);
  const commit = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  useEffect(() => setVol(item.audio.volumeDb), [item.audio.volumeDb]);
  const Icon = item.source.kind === "microphone" ? Mic : item.source.kind === "mediaFile" ? Music : Volume2;
  const set = (patch: Partial<AudioProps>) => onChange({ ...item.audio, ...patch });

  return (
    <li className="grid grid-cols-[12rem_1fr_auto] items-center gap-4 py-3">
      <div className="flex min-w-0 items-center gap-2">
        <Icon className="size-4 shrink-0 text-muted" aria-hidden />
        <span className="truncate text-sm font-medium">{item.name}</span>
        {!item.visible && <Badge>Hidden</Badge>}
      </div>
      <div className="space-y-2">
        <Meter levels={levels} id={item.id} />
        <div className="flex items-center gap-3">
          <input
            type="range"
            aria-label={`${item.name} volume`}
            min={METER_FLOOR}
            max={isPro ? 20 : 0}
            step={0.5}
            value={Math.max(METER_FLOOR, vol)}
            onChange={(e) => {
              const v = Number(e.target.value);
              setVol(v);
              clearTimeout(commit.current);
              commit.current = setTimeout(() => set({ volumeDb: v }), 200);
            }}
            className="h-1 flex-1 accent-[var(--color-accent)]"
          />
          <span className="w-16 text-right font-mono text-xs tabular-nums text-muted">{vol <= METER_FLOOR ? "−∞ dB" : `${vol > 0 ? "+" : ""}${vol.toFixed(1)} dB`}</span>
        </div>
      </div>
      <div className="flex items-center gap-2">
        <Peak levels={levels} item={item} />
        {isPro && (
          <div className="flex gap-0.5" role="group" aria-label={`${item.name} tracks`}>
            {[0, 1, 2, 3, 4, 5].map((t) => {
              const on = (item.audio.tracks & (1 << t)) !== 0;
              return (
                <button
                  key={t}
                  type="button"
                  aria-label={`${item.name} on track ${t + 1}`}
                  aria-pressed={on}
                  title={t === 0 ? "Track 1 (also the stream)" : `Track ${t + 1}`}
                  onClick={() => set({ tracks: on ? item.audio.tracks & ~(1 << t) : item.audio.tracks | (1 << t) })}
                  className={cx("size-6 rounded text-[11px] font-medium", on ? "bg-accent text-white" : "bg-panel-3 text-faint hover:text-fg")}
                >
                  {t + 1}
                </button>
              );
            })}
          </div>
        )}
        {isPro && (
          <Select
            aria-label={`${item.name} monitoring`}
            className="h-8 w-40 text-xs"
            value={item.audio.monitoring}
            onChange={(e) => set({ monitoring: e.target.value as Monitoring })}
            options={[
              { value: "off", label: "Monitor off" },
              { value: "monitorOnly", label: "Monitor only (mute output)" },
              { value: "monitorAndOutput", label: "Monitor and output" },
            ]}
          />
        )}
        <button
          type="button"
          aria-label={`${item.audio.muted ? "Unmute" : "Mute"} ${item.name}`}
          aria-pressed={item.audio.muted}
          onClick={() => set({ muted: !item.audio.muted })}
          className={cx("rounded-md p-2", item.audio.muted ? "bg-danger/15 text-danger" : "text-muted hover:bg-panel-2 hover:text-fg")}
        >
          {item.audio.muted ? <VolumeX className="size-4" /> : <Volume2 className="size-4" />}
        </button>
      </div>
    </li>
  );
}

export function AudioPage() {
  const { backend, engine, isPro } = useReadyApp();
  const [st, setSt] = useState<ScenesState | null>(null);
  const [levels] = useState(() => new Levels());
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const load = () => void backend.getScenes().then(setSt).catch((e) => setError(toBackendError(e).message));
    load();
    // Workflows and Stream Deck keys mute sources too.
    return backend.onScenesChanged(load);
  }, [backend]);

  const scene = st?.collection.scenes.find((s) => s.id === st.activeSceneId);
  const items = scene?.items.filter(hasAudio) ?? [];
  const metered = engine.state === "ready" && items.length > 0;

  useEffect(() => {
    if (!metered) return;
    let waiting = false;
    const read = () => {
      if (waiting) return; // a slow answer never piles up
      waiting = true;
      backend
        .getAudioLevels()
        .then((ls) => levels.set(ls))
        .catch(() => {}) // meters are best-effort
        .finally(() => (waiting = false));
    };
    read();
    return whileVisible(read, LEVEL_POLL_MS);
  }, [backend, metered, levels]);

  return (
    <div>
      <PageHeader
        title="Audio"
        description="Mixer for the active scene. Meters show each source's level after its volume; a muted source keeps its meter so you can check it is working."
      />
      {engine.state !== "ready" && (
        <Notice tone="warning" title="Meters need the media engine" className="mb-4">
          Volume and mute settings are saved and apply as soon as the engine runs.
        </Notice>
      )}
      {error && <p role="alert" className="mb-3 text-sm text-danger">{error}</p>}
      <Card title={scene ? `Mixer · ${scene.name}` : "Mixer"} description="Green is a healthy level, amber is loud, red risks distortion. Aim for speech peaking in the amber.">
        {!st ? (
          <Spinner label="Loading…" />
        ) : items.length === 0 ? (
          <p className="text-sm text-muted">This scene has no microphone, desktop audio, application audio or media source. Add one in Studio.</p>
        ) : (
          <ul aria-label="Mixer" className="divide-y divide-line">
            {items.map((item) => (
              <ChannelStrip
                key={item.id}
                item={item}
                levels={levels}
                isPro={isPro}
                onChange={(audio) => backend.updateSceneItem(item.id, { audio }).then(setSt).catch((e) => setError(toBackendError(e).message))}
              />
            ))}
          </ul>
        )}
        <p className="mt-4 text-xs text-muted">Noise suppression, gate, compressor, limiter, gain and EQ: select a source in Studio and use its Filters section.</p>
      </Card>
    </div>
  );
}
