import { Layers } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Field, Notice, Segmented, Select, TextInput, Toggle } from "../../components/ui";
import type { SceneItem, ScenesState, SourceSpec, Transform } from "../../lib/types";
import { FileField } from "./FileField";
import { FiltersSection } from "./FiltersSection";
import { PageFields } from "./PageFields";
import { KIND_META, WINDOW_KINDS, WindowPicker, deviceIdOf, useDevices, useWindows, withDevice } from "./sourceKinds";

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

function GameSettings({ item, source, windows, run }: { item: SceneItem; source: Extract<SourceSpec, { kind: "gameCapture" }>; windows: ReturnType<typeof useWindows>; run: (fn: () => Promise<ScenesState>) => Promise<unknown> }) {
  const { backend } = useReadyApp();
  // Chosen "a specific game", and still has to say which.
  const [choosing, setChoosing] = useState(false);
  const one = choosing || source.window !== null;
  const change = (patch: Partial<typeof source>) => run(() => backend.updateSceneItem(item.id, { source: { ...source, ...patch } }));
  return (
    <>
      <Segmented
        label="Which game"
        value={one ? "window" : "any"}
        onChange={(v) => {
          setChoosing(v === "window");
          if (v === "any" && source.window !== null) void change({ window: null });
        }}
        options={[{ value: "any", label: "Any fullscreen game" }, { value: "window", label: "A specific game" }]}
      />
      {one && <WindowPicker id="pp-window" label="Game" disabled={item.locked} value={source.window ?? ""} windows={windows} hint="Start the game first." onChange={(window) => void change({ window })} />}
      <Toggle label="Capture the mouse cursor" checked={source.captureCursor} disabled={item.locked} onChange={(captureCursor) => void change({ captureCursor })} />
    </>
  );
}

export function PropertiesPanel({ item, missing, run }: { item: SceneItem; /** Its file is gone. */ missing: boolean; run: (fn: () => Promise<ScenesState>) => Promise<boolean> }) {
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
      {missing && <Notice tone="warning" title="The file is gone">It was moved, renamed or deleted, so nothing shows. Choose it again below.</Notice>}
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
      {item.source.kind === "browser" && <PageFields key={item.id} value={item.source} disabled={item.locked} onSave={(source) => void run(() => backend.updateSceneItem(item.id, { source }))} />}
      {item.source.kind === "gameCapture" && <GameSettings key={item.id} item={item} source={item.source} windows={windows} run={run} />}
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
            <div className="grid grid-cols-4 items-end gap-2">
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
      {(isAudio || item.source.kind === "mediaFile" || item.source.kind === "browser") && <p className="text-xs text-muted">Volume, mute, monitoring and tracks are on the Audio page.</p>}
      <FiltersSection item={item} onSave={(filters) => run(() => backend.updateSceneItem(item.id, { filters }))} />
    </div>
  );
}
