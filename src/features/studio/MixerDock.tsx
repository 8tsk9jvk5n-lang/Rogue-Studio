import { Plus, SlidersHorizontal, Trash2, Volume2, VolumeX } from "lucide-react";
import { useCallback, useRef, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { AudioProps, SceneItem, ScenesState } from "../../lib/types";
import { AddSoundMenu, keyOf } from "../audio/AddSoundMenu";
import { hasAudio, type Levels, Meter, METER_FLOOR, useLevels, useVolume, volumeText } from "../audio/meters";
import { Dock, IconButton } from "./Dock";

function Strip({ item, levels, onChange, picked, onPick, onRemove }: { item: SceneItem; levels: Levels; onChange: (a: AudioProps) => void; picked?: boolean; onPick?: () => void; onRemove?: () => void }) {
  const { isPro } = useReadyApp();
  const [vol, setVol] = useVolume(item, onChange);
  const { muted } = item.audio;
  const icon = "rounded p-0.5";
  return (
    <li className="space-y-1 px-1.5 py-1.5">
      <div className="flex items-center gap-1.5 text-xs">
        {onPick ? (
          <button type="button" className={cx("min-w-0 truncate rounded text-left hover:underline", picked && "font-medium text-accent-bright")} title={`${item.name}: name, device and filters`} aria-pressed={picked} onClick={onPick}>{item.name}</button>
        ) : (
          <span className="truncate" title={item.name}>{item.name}</span>
        )}
        <span className="ml-auto shrink-0 font-mono text-[11px] text-muted tabular-nums">{volumeText(vol)}</span>
        <button
          type="button"
          aria-label={`${muted ? "Unmute" : "Mute"} ${item.name}`}
          title={muted ? "Unmute" : "Mute"}
          aria-pressed={muted}
          onClick={() => onChange({ ...item.audio, muted: !muted })}
          className={cx(icon, muted ? "bg-danger/15 text-danger" : "text-muted hover:bg-panel-3 hover:text-fg")}
        >
          {muted ? <VolumeX className="size-4" /> : <Volume2 className="size-4" />}
        </button>
        {onRemove && (
          <button type="button" aria-label={`Remove ${item.name} from the mixer`} title="Remove from the mixer" onClick={onRemove} className={cx(icon, "text-muted hover:bg-panel-3 hover:text-danger")}>
            <Trash2 className="size-3.5" />
          </button>
        )}
      </div>
      <Meter levels={levels} id={item.id} thin />
      <input
        type="range"
        aria-label={`${item.name} volume`}
        min={METER_FLOOR}
        max={isPro ? 20 : 0}
        step={0.5}
        value={Math.max(METER_FLOOR, vol)}
        onChange={(e) => setVol(Number(e.target.value))}
        className="block h-1 w-full accent-[var(--color-accent)]"
      />
    </li>
  );
}

/** The sound that's live: channels for every scene, then what this scene adds. */
export function MixerDock({ items, mixer, picked, onChange, onAdded, onPick, onRemove, onError }: {
  items: SceneItem[];
  mixer: SceneItem[];
  /** The channel whose properties are open. */
  picked: string | null;
  onChange: (id: string, a: AudioProps) => void;
  onAdded: (s: ScenesState) => void;
  onPick: (id: string) => void;
  onRemove: (channel: SceneItem) => void;
  onError: (message: string) => void;
}) {
  const { backend, navigate, engine } = useReadyApp();
  const [adding, setAdding] = useState(false);
  const plus = useRef<HTMLSpanElement>(null);
  const close = useCallback(() => setAdding(false), []);
  const inMixer = new Set(mixer.map((c) => keyOf(c.source)));
  const own = items.filter((i) => hasAudio(i) && !inMixer.has(keyOf(i.source)));
  const levels = useLevels(mixer.length + own.length > 0);
  const quick = (kind: "desktopAudio" | "microphone", name: string) => void backend.addMixerChannels([{ source: { kind, deviceId: null }, name }]).then(onAdded, (e) => onError(toBackendError(e).message));
  const heading = (text: string) => mixer.length > 0 && own.length > 0 && <h3 className="px-1.5 pt-1 text-[11px] text-faint">{text}</h3>;
  return (
    <Dock
      title="Audio mixer"
      tools={
        <>
          <span ref={plus} className="flex">
            <IconButton label="Add sound" strong disabled={engine.state !== "ready"} onClick={() => setAdding(!adding)}><Plus className="size-4" /></IconButton>
          </span>
          <span className="flex-1" />
          <IconButton label="Open the big mixer" onClick={() => navigate("audio")}><SlidersHorizontal className="size-4" /></IconButton>
        </>
      }
    >
      <AddSoundMenu anchor={adding ? plus : null} mixer={mixer} onClose={close} onAdded={onAdded} onRemove={onRemove} />
      {mixer.length + own.length === 0 ? (
        <div className="space-y-2 p-2 text-xs text-muted">
          <p>There's no sound: viewers would hear nothing.</p>
          <div className="flex flex-wrap gap-1.5">
            <Button size="sm" onClick={() => quick("desktopAudio", "Desktop audio")}>Add desktop audio</Button>
            <Button size="sm" onClick={() => quick("microphone", "Microphone")}>Add microphone</Button>
          </div>
          <p>Other channels, such as Wave Link? Use +.</p>
        </div>
      ) : (
        <>
          {heading("In every scene")}
          {mixer.length > 0 && (
            <ul aria-label="Mixer for every scene" className="divide-y divide-line">
              {mixer.map((c) => (
                <Strip key={c.id} item={c} levels={levels} onChange={(a) => onChange(c.id, a)} picked={picked === c.id} onPick={() => onPick(c.id)} onRemove={() => onRemove(c)} />
              ))}
            </ul>
          )}
          {heading("Only in this scene")}
          {own.length > 0 && (
            <ul aria-label="Mixer" className="divide-y divide-line">
              {own.map((i) => (
                <Strip key={i.id} item={i} levels={levels} onChange={(a) => onChange(i.id, a)} />
              ))}
            </ul>
          )}
        </>
      )}
    </Dock>
  );
}
