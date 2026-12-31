import { SlidersHorizontal, Volume2, VolumeX } from "lucide-react";
import { useReadyApp } from "../../app/AppContext";
import { Button, cx } from "../../components/ui";
import type { AudioProps, SceneItem } from "../../lib/types";
import { hasAudio, type Levels, Meter, METER_FLOOR, useLevels, useVolume, volumeText } from "../audio/meters";
import { Dock, IconButton } from "./Dock";

function Strip({ item, levels, onChange }: { item: SceneItem; levels: Levels; onChange: (a: AudioProps) => void }) {
  const { isPro } = useReadyApp();
  const [vol, setVol] = useVolume(item, onChange);
  const { muted } = item.audio;
  return (
    <li className="space-y-1 px-1.5 py-2">
      <div className="flex items-baseline justify-between gap-2 text-xs">
        <span className="truncate" title={item.name}>{item.name}</span>
        <span className="shrink-0 font-mono text-muted tabular-nums">{volumeText(vol)}</span>
      </div>
      <Meter levels={levels} id={item.id} />
      <div className="flex items-center gap-2">
        <input
          type="range"
          aria-label={`${item.name} volume`}
          min={METER_FLOOR}
          max={isPro ? 20 : 0}
          step={0.5}
          value={Math.max(METER_FLOOR, vol)}
          onChange={(e) => setVol(Number(e.target.value))}
          className="h-1 min-w-0 flex-1 accent-[var(--color-accent)]"
        />
        <button
          type="button"
          aria-label={`${muted ? "Unmute" : "Mute"} ${item.name}`}
          title={muted ? "Unmute" : "Mute"}
          aria-pressed={muted}
          onClick={() => onChange({ ...item.audio, muted: !muted })}
          className={cx("rounded p-1", muted ? "bg-danger/15 text-danger" : "text-muted hover:bg-panel-3 hover:text-fg")}
        >
          {muted ? <VolumeX className="size-4" /> : <Volume2 className="size-4" />}
        </button>
      </div>
    </li>
  );
}

/** The sound of what's live. */
export function MixerDock({ items, onChange, onAdd }: { items: SceneItem[]; onChange: (id: string, a: AudioProps) => void; /** Not while another scene than this one is open. */ onAdd?: (kind: "desktopAudio" | "microphone") => void }) {
  const { navigate } = useReadyApp();
  const sounding = items.filter(hasAudio);
  const levels = useLevels(sounding.length > 0);
  return (
    <Dock
      title="Audio mixer"
      extra={
        <IconButton label="Open the big mixer" onClick={() => navigate("audio")}>
          <SlidersHorizontal className="size-3.5" />
        </IconButton>
      }
    >
      {sounding.length === 0 ? (
        <div className="space-y-2 p-2 text-xs text-muted">
          <p>This scene has no sound: viewers would hear nothing.</p>
          {onAdd && (
            <div className="flex flex-wrap gap-1.5">
              <Button size="sm" onClick={() => onAdd("desktopAudio")}>Add desktop audio</Button>
              <Button size="sm" onClick={() => onAdd("microphone")}>Add microphone</Button>
            </div>
          )}
        </div>
      ) : (
        <ul aria-label="Mixer" className="divide-y divide-line">
          {sounding.map((i) => (
            <Strip key={i.id} item={i} levels={levels} onChange={(a) => onChange(i.id, a)} />
          ))}
        </ul>
      )}
    </Dock>
  );
}
