import { Mic, Music, Plus, Trash2, Volume2, VolumeX } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, Notice, PageHeader, Select, Spinner, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { AudioProps, Monitoring, SceneItem, ScenesState } from "../../lib/types";
import { AddSoundMenu, keyOf } from "./AddSoundMenu";
import { hasAudio, Levels, Meter, METER_FLOOR, Peak, useLevels, useVolume, volumeText } from "./meters";

function ChannelStrip({ item, levels, onChange, isPro, onRemove }: { item: SceneItem; levels: Levels; onChange: (a: AudioProps) => void; isPro: boolean; /** Only for a channel that isn't a source. */ onRemove?: () => void }) {
  const Icon = item.source.kind === "microphone" ? Mic : item.source.kind === "mediaFile" ? Music : Volume2;
  const set = (patch: Partial<AudioProps>) => onChange({ ...item.audio, ...patch });
  const [vol, setVol] = useVolume(item, onChange);

  return (
    <li className="grid grid-cols-[12rem_1fr_auto] items-center gap-4 py-3">
      <div className="flex min-w-0 items-center gap-2">
        <Icon className="size-4 shrink-0 text-muted" aria-hidden />
        <span className="truncate text-sm font-medium">{item.name}</span>
        {!item.visible && <Badge>Hidden</Badge>}
        {onRemove && <Badge>All scenes</Badge>}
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
            onChange={(e) => setVol(Number(e.target.value))}
            className="h-1 flex-1 accent-[var(--color-accent)]"
          />
          <span className="w-16 text-right font-mono text-xs tabular-nums text-muted">{volumeText(vol)}</span>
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
        {onRemove && (
          <Button size="sm" variant="ghost" aria-label={`Remove ${item.name} from the mixer`} title="Remove from the mixer" onClick={onRemove}>
            <Trash2 className="size-3.5" />
          </Button>
        )}
      </div>
    </li>
  );
}

export function AudioPage() {
  const { backend, engine, isPro } = useReadyApp();
  const [st, setSt] = useState<ScenesState | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    const load = () => void backend.getScenes().then(setSt).catch((e) => setError(toBackendError(e).message));
    load();
    // Workflows and Stream Deck keys mute sources too.
    return backend.onScenesChanged(load);
  }, [backend]);

  const scene = st?.collection.scenes.find((s) => s.id === st.activeSceneId);
  const mixer = st?.mixer ?? [];
  const inMixer = new Set(mixer.map((c) => keyOf(c.source)));
  const items = [...mixer, ...(scene?.items.filter((i) => hasAudio(i) && !inMixer.has(keyOf(i.source))) ?? [])];
  const [adding, setAdding] = useState(false);
  const plus = useRef<HTMLSpanElement>(null);
  const close = useCallback(() => setAdding(false), []);
  const remove = (c: SceneItem) => void backend.removeSceneItem(c.id).then(setSt).catch((e) => setError(toBackendError(e).message));
  const levels = useLevels(items.length > 0);


  return (
    <div>
      <PageHeader
        title="Audio"
        description="The sound of all scenes, and of the scene that's open. Meters show each source's level after its volume; a muted source keeps its meter so you can check it is working."
        actions={<span ref={plus}><Button variant="primary" icon={<Plus className="size-4" />} disabled={engine.state !== "ready"} onClick={() => setAdding(!adding)}>Add sound</Button></span>}
      />
      <AddSoundMenu anchor={adding ? plus : null} mixer={mixer} onClose={close} onAdded={setSt} onRemove={remove} />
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
          <p className="text-sm text-muted">No sound yet: viewers would hear nothing. Choose Add sound.</p>
        ) : (
          <ul aria-label="Mixer" className="divide-y divide-line">
            {items.map((item) => (
              <ChannelStrip
                key={item.id}
                item={item}
                levels={levels}
                isPro={isPro}
                onRemove={mixer.some((c) => c.id === item.id) ? () => remove(item) : undefined}
                onChange={(audio) => backend.updateSceneItem(item.id, { audio }).then(setSt).catch((e) => setError(toBackendError(e).message))}
              />
            ))}
          </ul>
        )}
        <p className="mt-4 text-xs text-muted">Noise suppression, gate, compressor, limiter, gain and EQ: in Studio, click the name in the mixer or the source, and use its Filters section.</p>
      </Card>
    </div>
  );
}
