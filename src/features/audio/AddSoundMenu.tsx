import { AudioLines, Check, ChevronDown, ChevronRight, Mic, RefreshCw, Volume2 } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from "react";
import { useReadyApp } from "../../app/AppContext";
import { cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Device, SceneItem, ScenesState, SourceSpec } from "../../lib/types";

interface Sound {
  source: SourceSpec;
  /** Of the channel. */
  name: string;
  /** In the list, when that says more. */
  label?: string;
}

export const keyOf = (s: SourceSpec) => JSON.stringify("deviceId" in s ? { kind: s.kind, deviceId: s.deviceId } : s);

/** Windows gives every window of a program; its sound is the same one. */
function programs(windows: Device[]): Sound[] {
  const seen = new Set<string>();
  return windows
    .filter((w) => {
      const parts = w.id.split(":");
      const program = parts.length >= 3 ? parts.at(-1)!.toLowerCase() : w.id;
      return !seen.has(program) && seen.add(program);
    })
    .map((w) => ({ source: { kind: "applicationAudio", window: w.id }, name: w.name }));
}

const devices = (kind: "desktopAudio" | "microphone", first: Sound, list: Device[]): Sound[] => [
  first,
  ...list.filter((d) => d.id !== "default").map((d): Sound => ({ source: { kind, deviceId: d.id }, name: d.name })),
];

/**
 * The list under the mixer's +: everything that can make sound. A click puts
 * it in the mixer for every scene, another click takes it out. It stays open,
 * so you can choose more than one.
 */
export function AddSoundMenu({ anchor, mixer, onClose, onAdded, onRemove }: {
  /** The button it belongs to; null: closed. */
  anchor: RefObject<HTMLElement | null> | null;
  mixer: SceneItem[];
  onClose: () => void;
  onAdded: (s: ScenesState) => void;
  onRemove: (channel: SceneItem) => void;
}) {
  const { backend, engine } = useReadyApp();
  const ref = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState<{ left: number; top?: number; bottom?: number; maxHeight: number }>({ left: 0, maxHeight: 400 });
  const [outputs, setOutputs] = useState<Sound[] | null>(null);
  const [mics, setMics] = useState<Sound[] | null>(null);
  const [apps, setApps] = useState<Sound[] | null>(null);
  const [showApps, setShowApps] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const open = anchor !== null;

  // One list that can't be read doesn't hide the others.
  const get = useCallback(
    (kind: "audioOutput" | "microphone" | "window") =>
      backend.listDevices(kind).catch((e) => {
        setError(toBackendError(e).message);
        return [] as Device[];
      }),
    [backend],
  );
  const look = useCallback(() => {
    setError(null);
    setApps(null);
    void get("audioOutput").then((l) => setOutputs(devices("desktopAudio", { source: { kind: "desktopAudio", deviceId: null }, name: "Desktop audio", label: "Desktop audio (standard output)" }, l)));
    void get("microphone").then((l) => setMics(devices("microphone", { source: { kind: "microphone", deviceId: null }, name: "Microphone", label: "Standard microphone" }, l)));
  }, [get]);

  useEffect(() => {
    if (open) {
      setShowApps(false);
      look();
    }
  }, [open, look]);
  useEffect(() => {
    if (open && showApps && !apps) void get("window").then((l) => setApps(programs(l)));
  }, [open, showApps, apps, get]);

  // Where there's most room: above the button in Studio, under it on the Audio page.
  useLayoutEffect(() => {
    const r = anchor?.current?.getBoundingClientRect();
    if (!r) return;
    const left = Math.max(4, Math.min(r.left, window.innerWidth - 324));
    const above = r.top > window.innerHeight - r.bottom;
    const maxHeight = Math.min(440, (above ? r.top : window.innerHeight - r.bottom) - 12);
    setPlace(above ? { left, bottom: window.innerHeight - r.top + 4, maxHeight } : { left, top: r.bottom + 4, maxHeight });
  }, [anchor]);
  useEffect(() => {
    if (!open) return;
    ref.current?.focus({ preventScroll: true });
    const press = (e: Event) => {
      const t = e.target as Node;
      if (!ref.current?.contains(t) && !anchor?.current?.contains(t)) onClose();
    };
    window.addEventListener("pointerdown", press, true);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("pointerdown", press, true);
      window.removeEventListener("resize", onClose);
    };
  }, [open, anchor, onClose]);

  if (!open) return null;

  async function toggle(s: Sound) {
    const there = mixer.find((c) => keyOf(c.source) === keyOf(s.source));
    if (there) return onRemove(there);
    setBusy(true);
    setError(null);
    try {
      onAdded(await backend.addMixerChannels([{ source: s.source, name: s.name }]));
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }

  function key(e: KeyboardEvent) {
    if (e.key === "Escape" || e.key === "Tab") {
      e.preventDefault();
      return onClose();
    }
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...ref.current!.querySelectorAll<HTMLElement>("button:not(:disabled)")];
    const i = all.indexOf(document.activeElement as HTMLElement);
    all[e.key === "ArrowDown" ? (i + 1) % all.length : (Math.max(i, 0) - 1 + all.length) % all.length]?.focus();
  }

  const row = "flex h-8 w-full items-center gap-2.5 rounded px-2 text-left text-sm hover:bg-accent-soft focus-visible:bg-accent-soft focus-visible:outline-none";
  const inMixer = new Set(mixer.map((c) => keyOf(c.source)));
  const list = (sounds: Sound[] | null, icon: ReactNode, none: string) =>
    !sounds ? (
      <p className="px-2 py-1.5 text-xs text-muted">Looking…</p>
    ) : !sounds.length ? (
      <p className="px-2 py-1.5 text-xs text-muted">{none}</p>
    ) : (
      sounds.map((s) => {
        const on = inMixer.has(keyOf(s.source));
        const label = s.label ?? s.name;
        return (
          <button key={keyOf(s.source)} type="button" role="menuitemcheckbox" aria-checked={on} aria-label={label} title={label} disabled={busy} onClick={() => void toggle(s)} className={row}>
            <span className="shrink-0 text-muted" aria-hidden>{icon}</span>
            <span className={cx("min-w-0 flex-1 truncate", on && "font-medium")}>{label}</span>
            {on && <Check className="size-4 shrink-0 text-accent-bright" aria-hidden />}
          </button>
        );
      })
    );
  const heading = "px-2 pt-2 pb-1 text-[11px] font-medium text-faint";

  return (
    <div ref={ref} role="menu" tabIndex={-1} aria-label="Add sound" onKeyDown={key} style={place} className="fixed z-50 flex w-80 flex-col rounded-md border border-line-strong bg-panel-2 text-sm shadow-2xl outline-none">
      <div className="min-h-0 flex-1 overflow-y-auto p-1">
        <p className={cx(heading, "pt-1")}>Outputs, also Wave Link channels</p>
        {list(outputs, <Volume2 className="size-4" />, "No outputs found.")}
        <p className={heading}>Microphones and inputs</p>
        {list(mics, <Mic className="size-4" />, "No microphones found.")}
        {engine.capabilities.applicationAudioCapture && (
          <>
            <hr className="my-1 border-line" />
            <button type="button" role="menuitem" aria-expanded={showApps} onClick={() => setShowApps(!showApps)} className={row}>
              <span className="shrink-0 text-muted" aria-hidden>{showApps ? <ChevronDown className="size-4" /> : <ChevronRight className="size-4" />}</span>
              Only one program
            </button>
            {showApps && list(apps, <AudioLines className="size-4" />, "No open programs found.")}
          </>
        )}
      </div>
      {error && <p role="alert" className="px-3 pb-2 text-xs text-danger">{error}</p>}
      <div className="border-t border-line p-1">
        <button type="button" role="menuitem" onClick={look} className={cx(row, "text-muted")}>
          <RefreshCw className="size-4 shrink-0" aria-hidden /> Look again
        </button>
      </div>
    </div>
  );
}
