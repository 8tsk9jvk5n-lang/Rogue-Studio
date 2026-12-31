// Level meters and volume, shared by the Audio page and the mixer in Studio.
import { useEffect, useRef, useState, useSyncExternalStore } from "react";
import { useReadyApp } from "../../app/AppContext";
import { cx } from "../../components/ui";
import type { AudioLevel, AudioProps, SceneItem } from "../../lib/types";
import { keepSame, whileVisible } from "../../lib/visible";

export const METER_FLOOR = -60;
const LEVEL_POLL_MS = 66; // ~15 updates per second while visible

export const hasAudio = (i: SceneItem) => i.source.kind === "microphone" || i.source.kind === "desktopAudio" || i.source.kind === "mediaFile" || i.source.kind === "applicationAudio" || i.source.kind === "browser";
const db = (v: number | null | undefined) => (v == null || !Number.isFinite(v) ? -Infinity : v);
/** Fixed zones on the -60..0 dB scale: green to -20 dB (66.7%), amber to -9 dB (85%), red above. */
const ZONES =
  "linear-gradient(to right, var(--color-success) 0%, var(--color-success) 66.7%, var(--color-warning) 66.7%, var(--color-warning) 85%, var(--color-danger) 85%)";
const pct = (v: number) => (v === -Infinity ? 0 : Math.max(0, Math.min(100, ((v - METER_FLOOR) / -METER_FLOOR) * 100)));

/** Current meter readings, outside React state: 15 updates a second redraw the meters, not the page. */
export class Levels {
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

export function Peak({ levels, item }: { levels: Levels; item: SceneItem }) {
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
export function Meter({ levels, id, thin }: { levels: Levels; id: string; /** For the small mixer in Studio. */ thin?: boolean }) {
  const level = useLevel(levels, id);
  const channels = level?.peakDb.length ? level.peakDb.length : 2;
  return (
    <div className={thin ? "space-y-0.5" : "space-y-1"} aria-hidden>
      {Array.from({ length: channels }, (_, c) => {
        const mag = db(level?.magnitudeDb[c]);
        const peak = db(level?.peakDb[c]);
        const clipping = peak >= -0.5;
        return (
          <div key={c} className={cx("relative overflow-hidden rounded-sm bg-panel-3", thin ? "h-1" : "h-2")}>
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

/** Reads the meters while the window is visible and something can sound. */
export function useLevels(any: boolean): Levels {
  const { backend, engine } = useReadyApp();
  const [levels] = useState(() => new Levels());
  const metered = engine.state === "ready" && any;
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
  return levels;
}

/** A fader: shows at once, saves when it's been still for a moment. */
export function useVolume(item: SceneItem, onChange: (a: AudioProps) => void): [number, (v: number) => void] {
  const [vol, setVol] = useState(item.audio.volumeDb);
  const commit = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const latest = useRef({ item, onChange });
  latest.current = { item, onChange };
  useEffect(() => setVol(item.audio.volumeDb), [item.audio.volumeDb]);
  return [
    vol,
    (v) => {
      setVol(v);
      clearTimeout(commit.current);
      commit.current = setTimeout(() => latest.current.onChange({ ...latest.current.item.audio, volumeDb: v }), 200);
    },
  ];
}

export const volumeText = (v: number) => (v <= METER_FLOOR ? "−∞ dB" : `${v > 0 ? "+" : ""}${v.toFixed(1)} dB`);
