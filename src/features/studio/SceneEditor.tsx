import {
  AppWindow,
  ArrowDown,
  AudioLines,
  Gamepad2,
  RefreshCw,
  ArrowUp,
  Camera,
  Copy,
  Download,
  Folder,
  FolderPlus,
  FolderMinus,
  Image as ImageIcon,
  Layers,
  Mic,
  Monitor,
  Music,
  Palette,
  Pencil,
  Plus,
  Trash2,
  Upload,
  Volume2,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Card, Dialog, Field, Notice, Segmented, Select, Spinner, TextInput, Toggle, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Device, DeviceKind, EngineCapabilities, OverlaySummary, PlacedLayer, SceneItem, ScenesState, SourceKind, SourceSpec, Transform } from "../../lib/types";
import { FileField, fileTitle } from "./FileField";
import { FiltersSection } from "./FiltersSection";
import { LayerFrame } from "./LayerFrame";
import { LayerList } from "./LayerList";
import { bottomFirst, freeFolderName, intoNewFolder, renameFolder, sameOrder, step, topFirst, type Picked } from "./layers";
import { PreviewPanel } from "./PreviewPanel";
import { TransitionBar } from "./TransitionBar";
import { useSceneLayout } from "./useSceneLayout";

type Capability = keyof EngineCapabilities;
const KIND_META: Record<SourceKind, { label: string; icon: typeof Monitor; device?: DeviceKind; needs?: Capability; unavailable?: string }> = {
  display: { label: "Display capture", icon: Monitor, device: "display" },
  gameCapture: { label: "Game capture", icon: Gamepad2, needs: "gameCapture", unavailable: "Windows only" },
  windowCapture: { label: "Window capture", icon: AppWindow, needs: "windowCapture", unavailable: "not available on this computer" },
  applicationAudio: { label: "Application audio", icon: AudioLines, needs: "applicationAudioCapture", unavailable: "Windows 10 or later" },
  camera: { label: "Camera", icon: Camera, device: "camera" },
  microphone: { label: "Microphone", icon: Mic, device: "microphone" },
  desktopAudio: { label: "Desktop audio", icon: Volume2, device: "audioOutput" },
  image: { label: "Image", icon: ImageIcon },
  mediaFile: { label: "Media file", icon: Music },
  colorFill: { label: "Colour", icon: Palette },
  overlay: { label: "Overlay", icon: Layers },
};
const KIND_ORDER: SourceKind[] = ["display", "gameCapture", "windowCapture", "camera", "microphone", "desktopAudio", "applicationAudio", "image", "mediaFile", "colorFill", "overlay"];
const WINDOW_KINDS: SourceKind[] = ["gameCapture", "windowCapture", "applicationAudio"];

/** A readable name for a saved window id (Windows "title:class:exe", Linux "id\r\nname\r\nclass", macOS a number). */
export function windowLabel(id: string, list: Device[] | null): string {
  const known = list?.find((d) => d.id === id);
  if (known) return known.name;
  if (id.includes("\r\n")) return id.split("\r\n")[1] || id;
  const parts = id.split(":");
  if (parts.length >= 3) {
    const exe = parts[parts.length - 1];
    const title = parts.slice(0, -2).join(":").replace(/#3A/g, ":");
    return title ? `${title} (${exe})` : exe;
  }
  return id;
}

function useWindows(active: boolean) {
  const { backend } = useReadyApp();
  const [list, setList] = useState<Device[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const refresh = useCallback(() => {
    setList(null);
    setError(null);
    backend
      .listDevices("window")
      .then(setList)
      .catch((e) => {
        setList([]);
        setError(toBackendError(e).message);
      });
  }, [backend]);
  useEffect(() => {
    if (active) refresh();
  }, [active, refresh]);
  return { list, error, refresh };
}

function WindowPicker({ id, label, value, onChange, windows, hint, disabled }: {
  id: string;
  label: string;
  value: string;
  onChange: (v: string) => void;
  windows: ReturnType<typeof useWindows>;
  hint?: string;
  disabled?: boolean;
}) {
  const { list, error, refresh } = windows;
  const options = (list ?? []).map((d) => ({ value: d.id, label: d.name }));
  if (value && !options.some((o) => o.value === value)) options.unshift({ value, label: `${windowLabel(value, list)} (not open now)` });
  return (
    <Field label={label} htmlFor={id} error={error} hint={!error && list && list.length === 0 ? "No windows found. Open the game or app first, then refresh." : hint}>
      <div className="flex gap-2">
        {list === null ? (
          <Spinner label="Looking for windows…" />
        ) : (
          <Select id={id} disabled={disabled} value={value} onChange={(e) => onChange(e.target.value)} options={[{ value: "", label: "Choose…", disabled: true }, ...options]} />
        )}
        <Button size="sm" variant="ghost" icon={<RefreshCw size={14} />} aria-label="Refresh window list" onClick={refresh} />
      </div>
    </Field>
  );
}

function useOverlays(active: boolean) {
  const { backend } = useReadyApp();
  const [list, setList] = useState<OverlaySummary[] | null>(null);
  useEffect(() => {
    if (!active) return;
    setList(null);
    backend.listOverlays().then(setList).catch(() => setList([]));
  }, [backend, active]);
  return list;
}

function hexToRgba(hex: string) {
  return ((parseInt(hex.slice(1), 16) << 8) | 0xff) >>> 0;
}

function deviceIdOf(s: SourceSpec): string | null {
  return "deviceId" in s ? s.deviceId : null;
}

function withDevice(s: SourceSpec, id: string | null): SourceSpec {
  switch (s.kind) {
    case "camera":
      return { kind: "camera", deviceId: id ?? "" };
    case "display":
    case "microphone":
    case "desktopAudio":
      return { ...s, deviceId: id };
    default:
      return s;
  }
}

function useDevices(kind: DeviceKind | undefined) {
  const { backend } = useReadyApp();
  const [devices, setDevices] = useState<Device[] | null>(null);
  useEffect(() => {
    if (!kind) return;
    setDevices(null);
    backend.listDevices(kind).then(setDevices).catch(() => setDevices([]));
  }, [backend, kind]);
  return devices;
}

// ------------------------------------------------------------ add source

function AddSourceDialog({ open, onClose, onAdd }: { open: boolean; onClose: () => void; onAdd: (s: SourceSpec, name?: string) => Promise<void> }) {
  const [kind, setKind] = useState<SourceKind>("display");
  const [deviceId, setDeviceId] = useState("");
  const [path, setPath] = useState("");
  const [color, setColor] = useState("#1a0c34");
  const [loop, setLoop] = useState(true);
  const [nameInput, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const meta = KIND_META[kind];
  const devices = useDevices(open ? meta.device : undefined);
  const overlays = useOverlays(open && kind === "overlay");
  const [overlayId, setOverlayId] = useState("");
  const { navigate, engine } = useReadyApp();
  const windows = useWindows(open && WINDOW_KINDS.includes(kind));
  const [windowId, setWindowId] = useState("");
  const [anyGame, setAnyGame] = useState<"any" | "window">("any");
  const [cursor, setCursor] = useState(false);
  const available = (k: SourceKind) => !KIND_META[k].needs || engine.capabilities[KIND_META[k].needs!];

  useEffect(() => {
    if (open) {
      setError(null);
      setName("");
    }
  }, [open]);
  useEffect(() => {
    setDeviceId("");
    setWindowId("");
    setPath("");
    setCursor(kind === "windowCapture");
  }, [kind]);

  async function submit() {
    let spec: SourceSpec;
    let name = nameInput;
    if (kind === "camera") {
      const id = deviceId || devices?.[0]?.id;
      if (!id) return setError("No camera was found. Connect one and try again.");
      spec = { kind, deviceId: id };
    } else if (kind === "display" || kind === "microphone" || kind === "desktopAudio") {
      spec = { kind, deviceId: deviceId || null };
    } else if (kind === "image") {
      if (!path.trim()) return setError("Choose an image first.");
      spec = { kind, path: path.trim() };
      if (!name.trim()) name = fileTitle(path.trim());
    } else if (kind === "mediaFile") {
      if (!path.trim()) return setError("Choose a video or sound first.");
      spec = { kind, path: path.trim(), looping: loop };
      if (!name.trim()) name = fileTitle(path.trim());
    } else if (kind === "gameCapture" || kind === "windowCapture" || kind === "applicationAudio") {
      if (!available(kind)) return setError(`${KIND_META[kind].label} is ${KIND_META[kind].unavailable}.`);
      const specific = kind !== "gameCapture" || anyGame === "window";
      if (specific && !windowId) return setError(kind === "applicationAudio" ? "Choose an application." : "Choose a window.");
      const title = specific ? windowLabel(windowId, windows.list) : "";
      if (kind === "gameCapture") spec = { kind, window: specific ? windowId : null, captureCursor: cursor };
      else if (kind === "windowCapture") spec = { kind, window: windowId, captureCursor: cursor };
      else spec = { kind, window: windowId };
      if (!name.trim() && title) name = kind === "applicationAudio" ? `${title} audio` : title;
    } else if (kind === "overlay") {
      const id = overlayId || overlays?.[0]?.id;
      if (!id) return setError("Create an overlay on the Overlays page first.");
      spec = { kind, overlayId: id };
      if (!name.trim()) name = overlays?.find((o) => o.id === id)?.name ?? "";
    } else {
      spec = { kind, rgba: hexToRgba(color) };
    }
    setBusy(true);
    setError(null);
    try {
      await onAdd(spec, name.trim() || undefined);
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
      title="Add source"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button variant="primary" busy={busy} onClick={submit}>Add</Button>
        </>
      }
    >
      <Field label="Type" htmlFor="as-kind">
        <Select
          id="as-kind"
          value={kind}
          onChange={(e) => setKind(e.target.value as SourceKind)}
          options={KIND_ORDER.map((k) => ({ value: k, label: available(k) ? KIND_META[k].label : `${KIND_META[k].label} (${KIND_META[k].unavailable})`, disabled: !available(k) }))}
        />
      </Field>
      {meta.device && (
        <Field label="Device" htmlFor="as-device" hint={devices && devices.length === 0 && kind === "camera" ? "No cameras found." : undefined}>
          {devices === null ? (
            <Spinner label="Looking for devices…" />
          ) : (
            <Select
              id="as-device"
              value={deviceId}
              onChange={(e) => setDeviceId(e.target.value)}
              options={[
                ...(kind === "camera" ? [] : [{ value: "", label: "Default" }]),
                ...devices.filter((d) => d.id !== "default").map((d) => ({ value: d.id, label: d.name })),
              ]}
            />
          )}
        </Field>
      )}
      {kind === "image" && (
        <FileField id="as-path" label="Image file" kind="image" value={path} onChange={setPath} hint="PNG, JPG, GIF or WebP." />
      )}
      {kind === "mediaFile" && (
        <>
          <FileField id="as-path" label="Media file" kind="media" value={path} onChange={setPath} hint="A video or sound: MP4, MKV, MOV, WebM, MP3, WAV…" />
          <Toggle label="Loop" checked={loop} onChange={setLoop} />
        </>
      )}
      {kind === "gameCapture" && (
        <>
          <Segmented
            label="Which game"
            value={anyGame}
            onChange={setAnyGame}
            options={[{ value: "any", label: "Any fullscreen game" }, { value: "window", label: "A specific game" }]}
          />
          {anyGame === "window" && (
            <WindowPicker id="as-window" label="Game" value={windowId} onChange={setWindowId} windows={windows} hint="Start the game first. It is recognised by its program file, so it's found again next time." />
          )}
          <Toggle label="Capture the mouse cursor" checked={cursor} onChange={setCursor} />
          <p className="text-xs text-muted">Hooks into the game like OBS does: fullscreen works and it costs little. Some anti-cheat systems block it; use Window or Display capture for those games.</p>
        </>
      )}
      {kind === "windowCapture" && (
        <>
          <WindowPicker id="as-window" label="Window" value={windowId} onChange={setWindowId} windows={windows} />
          <Toggle label="Capture the mouse cursor" checked={cursor} onChange={setCursor} />
        </>
      )}
      {kind === "applicationAudio" && (
        <WindowPicker id="as-window" label="Application" value={windowId} onChange={setWindowId} windows={windows} hint="Only this app's sound is captured, e.g. just the game or just your music." />
      )}
      {kind === "overlay" && (
        overlays === null ? (
          <Spinner label="Loading overlays…" />
        ) : overlays.length === 0 ? (
          <Notice tone="info" title="No overlays yet">
            Overlays hold chat, alerts, goals and more.{" "}
            <button type="button" className="underline" onClick={() => { onClose(); navigate("overlays"); }}>Create one on the Overlays page</button>.
          </Notice>
        ) : (
          <Field label="Overlay" htmlFor="as-overlay" hint="Drawn by Rogue Studio at the overlay's own size; it fits the canvas unless you change its position.">
            <Select id="as-overlay" value={overlayId || overlays[0].id} onChange={(e) => setOverlayId(e.target.value)} options={overlays.map((o) => ({ value: o.id, label: `${o.name} (${o.width} × ${o.height})` }))} />
          </Field>
        )
      )}
      {kind === "colorFill" && (
        <Field label="Colour" htmlFor="as-color">
          <input id="as-color" type="color" value={color} onChange={(e) => setColor(e.target.value)} className="h-9 w-20 rounded border border-line-strong bg-bg" />
        </Field>
      )}
      <Field label="Name (optional)" htmlFor="as-name">
        <TextInput id="as-name" value={nameInput} maxLength={64} placeholder={meta.label} onChange={(e) => setName(e.target.value)} />
      </Field>
      {error && <p role="alert" className="text-sm text-danger">{error}</p>}
    </Dialog>
  );
}

// ------------------------------------------------------------ properties

function OverlaySourceInfo({ overlayId }: { overlayId: string }) {
  const { backend, navigate } = useReadyApp();
  const [name, setName] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    backend.getOverlay(overlayId).then((o) => setName(o.name)).catch(() => setName(null));
  }, [backend, overlayId]);
  return (
    <div className="space-y-2">
      <p className="text-xs text-muted">{name === null ? "This overlay no longer exists." : name ? `Shows the overlay "${name}".` : "Loading…"}</p>
      {name && (
        <Button size="sm" icon={<Layers size={14} />} onClick={() => navigate("overlays")}>
          Edit overlay
        </Button>
      )}
    </div>
  );
}

function NumberField({ label, value, onChange, step = 1, suffix }: { label: string; value: number; onChange: (n: number) => void; step?: number; suffix?: string }) {
  const id = `tf-${label.replace(/\W/g, "")}`;
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id} className="text-[11px] text-muted">{label}{suffix && ` (${suffix})`}</label>
      <TextInput id={id} type="number" step={step} className="h-8 w-full font-mono text-xs" value={Number.isFinite(value) ? value : ""} onChange={(e) => onChange(Number(e.target.value))} />
    </div>
  );
}

function PropertiesPanel({ item, run }: { item: SceneItem; run: (fn: () => Promise<ScenesState>) => Promise<boolean> }) {
  const { backend, isPro } = useReadyApp();
  const meta = KIND_META[item.source.kind];
  const devices = useDevices(meta.device);
  const [name, setName] = useState(item.name);
  const [t, setT] = useState<Transform>(item.transform);
  const [file, setFile] = useState("");
  useEffect(() => {
    setName(item.name);
    setFile("path" in item.source ? item.source.path : "");
    setT(item.transform);
  }, [item]);

  const dirtyTransform = JSON.stringify(t) !== JSON.stringify(item.transform);
  const isAudio = item.source.kind === "microphone" || item.source.kind === "desktopAudio" || item.source.kind === "applicationAudio";
  const windows = useWindows(WINDOW_KINDS.includes(item.source.kind));

  return (
    <div className="space-y-4">
      <Field label="Name" htmlFor="pp-name">
        <TextInput
          id="pp-name"
          value={name}
          maxLength={64}
          onChange={(e) => setName(e.target.value)}
          onBlur={() => name.trim() && name !== item.name && run(() => backend.updateSceneItem(item.id, { name }))}
          onKeyDown={(e) => e.key === "Enter" && (e.target as HTMLInputElement).blur()}
        />
      </Field>
      {meta.device && devices && (
        <Field label="Device" htmlFor="pp-device">
          <Select
            id="pp-device"
            disabled={item.locked}
            value={deviceIdOf(item.source) ?? ""}
            onChange={(e) => run(() => backend.updateSceneItem(item.id, { source: withDevice(item.source, e.target.value || null) }))}
            options={[
              ...(item.source.kind === "camera" ? [] : [{ value: "", label: "Default" }]),
              ...devices.filter((d) => d.id !== "default").map((d) => ({ value: d.id, label: d.name })),
            ]}
          />
        </Field>
      )}
      {(item.source.kind === "image" || item.source.kind === "mediaFile") && (
        <FileField
          id="pp-file"
          label={item.source.kind === "image" ? "Image file" : "Media file"}
          kind={item.source.kind === "image" ? "image" : "media"}
          value={file}
          disabled={item.locked}
          onChange={setFile}
          onPick={(path) => {
            const s = item.source;
            if ((s.kind === "image" || s.kind === "mediaFile") && path !== s.path) void run(() => backend.updateSceneItem(item.id, { source: { ...s, path } })).then((ok) => !ok && setFile(s.path));
          }}
        />
      )}
      {item.source.kind === "overlay" && <OverlaySourceInfo overlayId={item.source.overlayId} />}
      {item.source.kind === "gameCapture" && (() => {
        const src = item.source;
        return (
          <>
            <Segmented
              label="Which game"
              value={src.window === null ? "any" : "window"}
              onChange={(v) => v === "any" && run(() => backend.updateSceneItem(item.id, { source: { ...src, window: null } }))}
              options={[{ value: "any", label: "Any fullscreen game" }, { value: "window", label: "A specific game" }]}
            />
            <WindowPicker
              id="pp-window"
              label="Game"
              disabled={item.locked}
              value={src.window ?? ""}
              windows={windows}
              onChange={(w) => run(() => backend.updateSceneItem(item.id, { source: { ...src, window: w } }))}
            />
            <Toggle label="Capture the mouse cursor" checked={src.captureCursor} disabled={item.locked} onChange={(captureCursor) => run(() => backend.updateSceneItem(item.id, { source: { ...src, captureCursor } }))} />
          </>
        );
      })()}
      {item.source.kind === "windowCapture" && (() => {
        const src = item.source;
        return (
          <>
            <WindowPicker id="pp-window" label="Window" disabled={item.locked} value={src.window} windows={windows} onChange={(w) => run(() => backend.updateSceneItem(item.id, { source: { ...src, window: w } }))} />
            <Toggle label="Capture the mouse cursor" checked={src.captureCursor} disabled={item.locked} onChange={(captureCursor) => run(() => backend.updateSceneItem(item.id, { source: { ...src, captureCursor } }))} />
          </>
        );
      })()}
      {item.source.kind === "applicationAudio" && (() => {
        const src = item.source;
        return <WindowPicker id="pp-window" label="Application" disabled={item.locked} value={src.window} windows={windows} onChange={(w) => run(() => backend.updateSceneItem(item.id, { source: { kind: "applicationAudio", window: w } }))} />;
      })()}
      {item.source.kind === "mediaFile" && (
        <>
          <Toggle
            label="Loop"
            checked={item.source.looping}
            disabled={item.locked}
            onChange={(looping) => {
              const path = item.source.kind === "mediaFile" ? item.source.path : "";
              void run(() => backend.updateSceneItem(item.id, { source: { kind: "mediaFile", path, looping } }));
            }}
          />
        </>
      )}
      {!isAudio && (
        <>
          <Toggle
            label="Fit to canvas"
            description="Scales the source to fill the canvas while keeping its shape."
            checked={t.fit}
            disabled={item.locked}
            onChange={(fit) => run(() => backend.updateSceneItem(item.id, { transform: { ...item.transform, fit } }))}
          />
          {isPro && !t.fit && (
            <div className="grid grid-cols-2 gap-2">
              <NumberField label="X" suffix="px" value={t.x} onChange={(x) => setT({ ...t, x })} />
              <NumberField label="Y" suffix="px" value={t.y} onChange={(y) => setT({ ...t, y })} />
              <NumberField label="Width scale" suffix="%" value={Math.round(t.scaleX * 1000) / 10} onChange={(v) => setT({ ...t, scaleX: v / 100 })} />
              <NumberField label="Height scale" suffix="%" value={Math.round(t.scaleY * 1000) / 10} onChange={(v) => setT({ ...t, scaleY: v / 100 })} />
              <NumberField label="Rotation" suffix="°" value={t.rotation} onChange={(rotation) => setT({ ...t, rotation })} />
            </div>
          )}
          {isPro && (
            <div className="grid grid-cols-4 gap-2">
              <NumberField label="Crop left" value={t.cropLeft} onChange={(v) => setT({ ...t, cropLeft: Math.max(0, Math.round(v)) })} />
              <NumberField label="Crop top" value={t.cropTop} onChange={(v) => setT({ ...t, cropTop: Math.max(0, Math.round(v)) })} />
              <NumberField label="Crop right" value={t.cropRight} onChange={(v) => setT({ ...t, cropRight: Math.max(0, Math.round(v)) })} />
              <NumberField label="Crop bottom" value={t.cropBottom} onChange={(v) => setT({ ...t, cropBottom: Math.max(0, Math.round(v)) })} />
            </div>
          )}
          {isPro && (
            <div className="flex justify-end gap-2">
              <Button size="sm" variant="ghost" disabled={!dirtyTransform} onClick={() => setT(item.transform)}>Revert</Button>
              <Button size="sm" variant="primary" disabled={!dirtyTransform || item.locked} onClick={() => run(() => backend.updateSceneItem(item.id, { transform: t }))}>
                Apply transform
              </Button>
            </div>
          )}
          {!isPro && !t.fit && <p className="text-xs text-muted">Drag it in the preview to move or resize it. Pro mode has the exact numbers.</p>}
        </>
      )}
      {(isAudio || item.source.kind === "mediaFile") && <p className="text-xs text-muted">Volume, mute, monitoring and tracks are on the Audio page.</p>}
      <FiltersSection item={item} onSave={(filters) => run(() => backend.updateSceneItem(item.id, { filters }))} />
    </div>
  );
}

// ------------------------------------------------------------ editor

/** Scenes without a folder first, then one group per folder (first-seen order). */
function groupByFolder(scenes: ScenesState["collection"]["scenes"]) {
  const groups = new Map<string, { scene: (typeof scenes)[number]; index: number }[]>();
  scenes.forEach((scene, index) => {
    const key = scene.folder ?? "";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key)!.push({ scene, index });
  });
  const entries = [...groups.entries()];
  entries.sort(([a], [b]) => (a === "" ? -1 : b === "" ? 1 : 0));
  return entries;
}

type NameDialog =
  | { kind: "rename"; sceneId: string; value: string; folder: string }
  | { kind: "duplicate"; sceneId: string; value: string }
  | { kind: "collection"; value: string }
  | null;

function IconButton({ label, onClick, children, disabled }: { label: string; onClick: () => void; children: ReactNode; disabled?: boolean }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      className="rounded p-1 text-muted hover:bg-panel-3 hover:text-fg disabled:cursor-not-allowed disabled:opacity-40"
    >
      {children}
    </button>
  );
}

/** Shortest time between two places sent while dragging: the preview shows about 10 pictures a second. */
const PLACE_MS = 80;

export function SceneEditor() {
  const { backend, isPro } = useReadyApp();
  const [st, setSt] = useState<ScenesState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [adding, setAdding] = useState(false);
  const [nameDialog, setNameDialog] = useState<NameDialog>(null);
  const [dialogError, setDialogError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    backend.getScenes().then(setSt).catch((e) => setError(toBackendError(e).message));
    // Automation can switch scenes or change sources; show it.
    return backend.onScenesChanged(() => {
      backend.getScenes().then(setSt).catch(() => {});
    });
  }, [backend]);

  const run = useCallback(
    async (fn: () => Promise<ScenesState>) => {
      setError(null);
      try {
        setSt(await fn());
        return true;
      } catch (e) {
        setError(toBackendError(e).message);
        return false;
      }
    },
    [],
  );

  const layout = useSceneLayout(st);

  // While a layer is dragged, only its newest place is sent, one at a time.
  const waiting = useRef<{ id: string; transform: Transform } | null>(null);
  const sending = useRef<Promise<void> | null>(null);
  const place = useCallback(
    (id: string, transform: Transform, done: boolean) => {
      waiting.current = { id, transform };
      sending.current ??= (async () => {
        while (waiting.current) {
          const next = waiting.current;
          waiting.current = null;
          if (!(await run(() => backend.updateSceneItem(next.id, { transform: next.transform })))) break;
          if (waiting.current) await new Promise((r) => setTimeout(r, PLACE_MS));
        }
        waiting.current = null;
        sending.current = null;
      })();
      return done ? sending.current : Promise.resolve();
    },
    [backend, run],
  );

  if (!st) return error ? <Notice tone="danger" title="Scenes could not be loaded">{error}</Notice> : <Spinner label="Loading scenes…" />;

  const scenes = st.collection.scenes;
  const studio = st.studioSceneId !== null;
  // In Studio mode you edit the off-air scene; otherwise the live one.
  const editingId = st.studioSceneId ?? st.activeSceneId;
  const activeIdx = scenes.findIndex((s) => s.id === editingId);
  const active = scenes[activeIdx];
  const items = active?.items ?? [];
  const order = topFirst(items);
  const selected = (picked && "layer" in picked && items.find((i) => i.id === picked.layer)) || null;
  const folder = picked && "folder" in picked && order.some((l) => l.folder === picked.folder) ? picked.folder : null;
  const chosen = selected || folder !== null ? picked : null;

  function moveScene(dir: -1 | 1) {
    const ids = scenes.map((s) => s.id);
    const j = activeIdx + dir;
    [ids[activeIdx], ids[j]] = [ids[j], ids[activeIdx]];
    void run(() => backend.reorderScenes(ids));
  }

  const arrange = (next: PlacedLayer[]) => (sameOrder(next, order) ? Promise.resolve(true) : run(() => backend.arrangeSceneItems(active.id, bottomFirst(next))));
  const canStep = (dir: -1 | 1) => chosen !== null && !sameOrder(step(order, chosen, dir), order);

  async function newFolder() {
    if (!selected) return;
    const name = freeFolderName(order);
    if (await arrange(intoNewFolder(order, selected.id, name))) setPicked({ folder: name });
  }

  async function nameFolder(from: string, to: string) {
    if (order.some((l) => l.folder === to)) return setError(`There is already a folder called "${to}" here.`);
    if (await arrange(renameFolder(order, from, to))) setPicked({ folder: to });
  }

  async function removeChosen() {
    // A folder goes, what's in it stays.
    const ok = folder !== null ? await arrange(renameFolder(order, folder, null)) : selected && (await run(() => backend.removeSceneItem(selected.id)));
    if (ok) setPicked(null);
  }

  async function submitName() {
    if (!nameDialog) return;
    setDialogError(null);
    try {
      const v = nameDialog.value;
      let next: ScenesState;
      if (nameDialog.kind === "rename") {
        const scene = st!.collection.scenes.find((x) => x.id === nameDialog.sceneId);
        next = v !== scene?.name ? await backend.renameScene(nameDialog.sceneId, v) : st!;
        if ((scene?.folder ?? "") !== nameDialog.folder.trim()) next = await backend.setSceneFolder(nameDialog.sceneId, nameDialog.folder.trim() || null);
      } else if (nameDialog.kind === "duplicate") {
        next = await backend.duplicateScene(nameDialog.sceneId, v);
      } else {
        next = await backend.createCollection(v);
      }
      setSt(next);
      setNameDialog(null);
    } catch (e) {
      setDialogError(toBackendError(e).message);
    }
  }

  const frame = layout && (
    <LayerFrame layout={layout} items={items} picked={selected?.id ?? null} onPick={(id) => setPicked(id === null ? null : { layer: id })} onChange={place} />
  );
  const canvas = layout ?? undefined;

  return (
    <div className="space-y-3">
      <TransitionBar studio={studio} onStudio={(on) => void run(() => backend.setStudioMode(on))} />
      {st.engineWarning && <Notice tone="warning" title="Part of this scene is unavailable">{st.engineWarning}</Notice>}
      {error && <p role="alert" className="text-sm text-danger">{error}</p>}
      {studio && (
        <div className="grid grid-cols-1 items-center gap-3 lg:grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)]">
          <PreviewPanel feed="studio" title={`Preview · ${active?.name ?? ""}`} compact canvas={canvas}>{frame}</PreviewPanel>
          <Button variant="primary" onClick={() => run(() => backend.studioTransition())}>Transition →</Button>
          <PreviewPanel title={`Program · ${scenes.find((x) => x.id === st.activeSceneId)?.name ?? ""}`} compact canvas={canvas} />
        </div>
      )}
      <div className="grid grid-cols-1 items-start gap-4 lg:grid-cols-[18rem_minmax(0,1fr)] min-[1700px]:grid-cols-[19rem_minmax(0,1fr)_21rem]">
        <div className="space-y-4 min-[1700px]:row-span-2">
          <Card
            title="Layers"
            actions={<Button size="sm" variant="primary" icon={<Plus className="size-3.5" />} aria-label="Add source" title="Add a source" onClick={() => setAdding(true)}>Add</Button>}
          >
            {items.length === 0 ? (
              <p className="py-6 text-center text-sm text-muted">This scene is empty. Add a display, camera or microphone to get started.</p>
            ) : (
              <LayerList
                items={items}
                order={order}
                icons={KIND_META}
                picked={chosen}
                onPick={setPicked}
                onArrange={(next) => void arrange(next)}
                onItem={(id, patch) => void run(() => backend.updateSceneItem(id, patch))}
                onRenameFolder={(from, to) => void nameFolder(from, to)}
                onFolder={(name, patch) => void run(() => backend.updateLayerFolder(active.id, name, patch))}
              />
            )}
            <div className="mt-3 flex items-center gap-1 border-t border-line pt-2">
              <IconButton label="Put in a new folder" disabled={!selected} onClick={() => void newFolder()}><FolderPlus className="size-4" /></IconButton>
              <IconButton label="Move source up" disabled={!canStep(-1)} onClick={() => chosen && void arrange(step(order, chosen, -1))}><ArrowUp className="size-4" /></IconButton>
              <IconButton label="Move source down" disabled={!canStep(1)} onClick={() => chosen && void arrange(step(order, chosen, 1))}><ArrowDown className="size-4" /></IconButton>
              <span className="flex-1" />
              <IconButton label={folder !== null ? "Remove folder, keep its layers" : "Remove source"} disabled={!chosen} onClick={() => void removeChosen()}>
                {folder !== null ? <FolderMinus className="size-4" /> : <Trash2 className="size-4" />}
              </IconButton>
            </div>
            <p className="mt-2 text-xs text-faint">Drag to change the order or into a folder. Double-click to rename.</p>
          </Card>

          <Card
            title="Scenes"
            actions={<Button size="sm" variant="ghost" aria-label="Add scene" icon={<Plus className="size-3.5" />} onClick={() => run(() => backend.createScene())} />}
          >
            {isPro && (
              <div className="mb-3 flex gap-2">
                <Select
                  aria-label="Scene collection"
                  className="h-8 flex-1 text-xs"
                  value={st.collection.id}
                  onChange={(e) => run(() => backend.setActiveCollection(e.target.value))}
                  options={st.collections.map((c) => ({ value: c.id, label: c.name }))}
                />
                <Button size="sm" variant="ghost" aria-label="New scene collection" onClick={() => { setDialogError(null); setNameDialog({ kind: "collection", value: "" }); }}>
                  <Plus className="size-3.5" />
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label="Export scene collection"
                  onClick={async () => {
                    setError(null);
                    setNotice(null);
                    try {
                      if (await backend.exportCollection(st.collection.id, st.collection.name)) setNotice(`Exported “${st.collection.name}”.`);
                    } catch (e) {
                      setError(toBackendError(e).message);
                    }
                  }}
                >
                  <Download className="size-3.5" />
                </Button>
                <Button
                  size="sm"
                  variant="ghost"
                  aria-label="Import scene collection"
                  onClick={async () => {
                    setError(null);
                    setNotice(null);
                    try {
                      const next = await backend.importCollection();
                      if (next) {
                        setSt(next);
                        setNotice(`Imported “${next.collection.name}”.`);
                      }
                    } catch (e) {
                      setError(toBackendError(e).message);
                    }
                  }}
                >
                  <Upload className="size-3.5" />
                </Button>
              </div>
            )}
            {notice && <p role="status" className="mb-2 text-xs text-success">{notice}</p>}
            <ul aria-label="Scenes" className="space-y-0.5">
              {groupByFolder(scenes).flatMap(([folder, group]) => [
                ...(folder
                  ? [
                      <li key={`f-${folder}`} aria-label={`Folder ${folder}`} className="flex items-center gap-1.5 px-2.5 pt-2 pb-1 text-[11px] font-medium tracking-wide text-faint uppercase">
                        <Folder className="size-3" aria-hidden /> {folder}
                      </li>,
                    ]
                  : []),
                ...group.map(({ scene: s, index: i }) => {
                const isActive = s.id === editingId;
                const isLive = s.id === st.activeSceneId;
                return (
                  <li key={s.id} className={folder ? "pl-3" : undefined}>
                    <div
                      role="button"
                      tabIndex={0}
                      aria-current={isActive ? "true" : undefined}
                      onClick={() => !isActive && run(() => (studio ? backend.setStudioScene(s.id) : backend.setActiveScene(s.id)))}
                      onKeyDown={(e) => e.key === "Enter" && !isActive && run(() => (studio ? backend.setStudioScene(s.id) : backend.setActiveScene(s.id)))}
                      className={cx(
                        "flex h-9 cursor-pointer items-center gap-1 rounded-md px-2.5 text-sm",
                        isActive ? "bg-accent-soft text-fg" : "text-muted hover:bg-panel-2 hover:text-fg",
                      )}
                    >
                      <span className="flex-1 truncate">{s.name}</span>
                      {studio && isLive && <span className="rounded bg-danger/15 px-1 text-[10px] font-medium text-danger" aria-label="On air">LIVE</span>}
                      {isActive && (
                        <>
                          <IconButton label="Move scene up" disabled={i === 0} onClick={() => moveScene(-1)}><ArrowUp className="size-3.5" /></IconButton>
                          <IconButton label="Move scene down" disabled={i === scenes.length - 1} onClick={() => moveScene(1)}><ArrowDown className="size-3.5" /></IconButton>
                          <IconButton label="Rename scene" onClick={() => { setDialogError(null); setNameDialog({ kind: "rename", sceneId: s.id, value: s.name, folder: s.folder ?? "" }); }}><Pencil className="size-3.5" /></IconButton>
                          <IconButton label="Duplicate scene" onClick={() => { setDialogError(null); setNameDialog({ kind: "duplicate", sceneId: s.id, value: `${s.name} copy` }); }}><Copy className="size-3.5" /></IconButton>
                          <IconButton label="Delete scene" disabled={scenes.length <= 1} onClick={() => run(() => backend.deleteScene(s.id))}><Trash2 className="size-3.5" /></IconButton>
                        </>
                      )}
                    </div>
                  </li>
                );
                }),
              ])}
            </ul>
          </Card>
        </div>

        {!studio && (
          <div className="min-w-0">
            <PreviewPanel canvas={canvas}>{frame}</PreviewPanel>
          </div>
        )}

        <Card title={selected ? `Properties of “${selected.name}”` : "Properties"} className={cx("lg:col-start-2", !studio && "min-[1700px]:col-start-3")}>
          {selected ? <PropertiesPanel item={selected} run={run} /> : <p className="text-sm text-muted">Choose a layer in the list or in the preview to change it.</p>}
        </Card>
      </div>

      <AddSourceDialog
        open={adding}
        onClose={() => setAdding(false)}
        onAdd={async (spec, name) => {
          const next = await backend.addSceneItem(active.id, spec, name);
          setSt(next);
          const added = next.collection.scenes.find((s) => s.id === active.id)?.items.at(-1);
          if (added) setPicked({ layer: added.id });
        }}
      />
      <Dialog
        open={nameDialog !== null}
        title={nameDialog?.kind === "rename" ? "Edit scene" : nameDialog?.kind === "duplicate" ? "Duplicate scene" : "New scene collection"}
        onClose={() => setNameDialog(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setNameDialog(null)}>Cancel</Button>
            <Button variant="primary" onClick={submitName}>Save</Button>
          </>
        }
      >
        <Field label="Name" htmlFor="nd-name" error={dialogError}>
          <TextInput
            id="nd-name"
            value={nameDialog?.value ?? ""}
            maxLength={64}
            onChange={(e) => nameDialog && setNameDialog({ ...nameDialog, value: e.target.value })}
            onKeyDown={(e) => e.key === "Enter" && submitName()}
          />
        </Field>
        {nameDialog?.kind === "rename" && (
          <Field label="Folder (optional)" htmlFor="nd-folder" hint="Scenes with the same folder are grouped together.">
            <TextInput
              id="nd-folder"
              value={nameDialog.folder}
              maxLength={64}
              onChange={(e) => setNameDialog({ ...nameDialog, folder: e.target.value })}
              onKeyDown={(e) => e.key === "Enter" && submitName()}
            />
          </Field>
        )}
      </Dialog>
    </div>
  );
}
