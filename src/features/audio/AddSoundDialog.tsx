import { AudioLines, Mic, RefreshCw, Volume2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog, Spinner, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Device, SceneItem, ScenesState, SourceSpec } from "../../lib/types";

export interface Sound {
  source: SourceSpec;
  name: string;
}
interface Group {
  title: string;
  hint: string;
  icon: typeof Mic;
  sounds: Sound[];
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

const devices = (kind: "desktopAudio" | "microphone", standard: string, list: Device[]): Sound[] => [
  { source: { kind, deviceId: null }, name: standard },
  ...list.filter((d) => d.id !== "default").map((d): Sound => ({ source: { kind, deviceId: d.id }, name: d.name })),
];

/** Everything on this computer that can make sound; tick what the mixer should have. */
export function AddSoundDialog({ open, mixer, onClose, onAdded }: { open: boolean; /** What's in the mixer already. */ mixer: SceneItem[]; onClose: () => void; onAdded: (s: ScenesState) => void }) {
  const { backend, engine } = useReadyApp();
  const [groups, setGroups] = useState<Group[] | null>(null);
  const [picked, setPicked] = useState<Map<string, Sound>>(new Map());
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const perProgram = engine.capabilities.applicationAudioCapture;

  const look = useCallback(async () => {
    setGroups(null);
    setError(null);
    // One list that can't be read doesn't hide the others.
    const get = (kind: "audioOutput" | "microphone" | "window") =>
      backend.listDevices(kind).catch((e) => {
        setError(toBackendError(e).message);
        return [] as Device[];
      });
    const [out, mics, windows] = await Promise.all([get("audioOutput"), get("microphone"), perProgram ? get("window") : []]);
    setGroups([
      { title: "Outputs", hint: "What plays on this computer. Channels of programs like Wave Link or Voicemeeter are here too.", icon: Volume2, sounds: devices("desktopAudio", "Desktop audio (the standard output)", out) },
      { title: "Microphones and inputs", hint: "Your voice, and mixes that a program gives back as an input.", icon: Mic, sounds: devices("microphone", "Microphone (the standard one)", mics) },
      { title: "One program", hint: "Only the sound of that program.", icon: AudioLines, sounds: programs(windows) },
    ]);
  }, [backend, perProgram]);

  useEffect(() => {
    if (!open) return;
    setPicked(new Map());
    void look();
  }, [open, look]);

  const there = new Set(mixer.map((c) => keyOf(c.source)));
  const toggle = (s: Sound) =>
    setPicked((now) => {
      const next = new Map(now);
      if (!next.delete(keyOf(s.source))) next.set(keyOf(s.source), s);
      return next;
    });

  async function add() {
    setBusy(true);
    setError(null);
    try {
      // "(the standard one)" explains the choice; the channel has the short name.
      onAdded(await backend.addMixerChannels([...picked.values()].map((s) => ({ source: s.source, name: s.name.replace(/ \(the standard.*\)$/, "") }))));
      onClose();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Dialog
      open={open}
      title="Add sound to the mixer"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" className="mr-auto" icon={<RefreshCw className="size-3.5" />} disabled={!groups} onClick={() => void look()}>Look again</Button>
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button variant="primary" busy={busy} disabled={!picked.size} onClick={() => void add()}>{picked.size > 1 ? `Add ${picked.size} channels` : "Add"}</Button>
        </>
      }
    >
      <p className="text-sm text-muted">Tick everything you want to hear in your stream. It plays in every scene and isn't added to your sources.</p>
      {!groups ? (
        <Spinner label="Looking for sound…" />
      ) : (
        <div className="max-h-[50vh] space-y-4 overflow-y-auto pr-1">
          {groups
            .filter((g) => g.sounds.length)
            .map((g) => (
              <fieldset key={g.title}>
                <legend className="text-sm font-medium">{g.title}</legend>
                <p className="mb-1.5 text-xs text-muted">{g.hint}</p>
                <ul className="space-y-0.5">
                  {g.sounds.map((s) => {
                    const key = keyOf(s.source);
                    const has = there.has(key);
                    return (
                      <li key={key}>
                        <label className={cx("flex items-center gap-2.5 rounded-md px-2 py-1.5 text-sm", has ? "text-faint" : "cursor-pointer hover:bg-panel-2")}>
                          <input type="checkbox" className="size-4 shrink-0 accent-[var(--color-accent)]" checked={has || picked.has(key)} disabled={has} onChange={() => toggle(s)} />
                          <g.icon className="size-4 shrink-0 text-muted" aria-hidden />
                          <span className="min-w-0 flex-1 truncate" title={s.name}>{s.name}</span>
                          {has && <span className="shrink-0 text-xs">in the mixer</span>}
                        </label>
                      </li>
                    );
                  })}
                </ul>
              </fieldset>
            ))}
        </div>
      )}
      <p className="text-xs text-muted">Something missing? Start the program or connect the device, then choose Look again. A mix that already has the other channels in it makes them sound twice: add the mix, or the channels.</p>
      {error && <p role="alert" className="text-sm text-danger">{error}</p>}
    </Dialog>
  );
}
