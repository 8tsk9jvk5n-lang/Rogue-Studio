// What every kind of source is called and looks like, and the fields that let
// somebody choose a window, a device or an overlay.
import { AppWindow, AudioLines, Camera, Gamepad2, Globe, Image as ImageIcon, Layers, Mic, Monitor, Music, Palette, RefreshCw, Volume2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Field, Select, Spinner } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Device, DeviceKind, EngineCapabilities, OverlaySummary, SourceKind, SourceSpec } from "../../lib/types";

type Capability = keyof EngineCapabilities;
export const KIND_META: Record<SourceKind, { label: string; hint: string; icon: typeof Monitor; device?: DeviceKind; needs?: Capability; unavailable?: string }> = {
  display: { label: "Display capture", hint: "Your whole screen", icon: Monitor, device: "display" },
  gameCapture: { label: "Game capture", hint: "A game, also fullscreen", icon: Gamepad2, needs: "gameCapture", unavailable: "Windows only" },
  windowCapture: { label: "Window capture", hint: "One program or browser", icon: AppWindow, needs: "windowCapture", unavailable: "not available on this computer" },
  applicationAudio: { label: "Application audio", hint: "The sound of one program", icon: AudioLines, needs: "applicationAudioCapture", unavailable: "Windows 10 or later" },
  camera: { label: "Camera", hint: "Webcam or capture card", icon: Camera, device: "camera" },
  microphone: { label: "Microphone", hint: "Your voice", icon: Mic, device: "microphone" },
  desktopAudio: { label: "Desktop audio", hint: "Everything you hear", icon: Volume2, device: "audioOutput" },
  image: { label: "Image", hint: "Pictures from your computer", icon: ImageIcon },
  mediaFile: { label: "Video or sound", hint: "Files from your computer", icon: Music },
  colorFill: { label: "Colour", hint: "A plain background", icon: Palette },
  browser: { label: "Web page", hint: "Alerts or chat from a link", icon: Globe, needs: "browser", unavailable: "not on this computer" },
  overlay: { label: "Overlay", hint: "Alerts, chat, goals", icon: Layers },
};
export const KIND_ORDER: SourceKind[] = ["display", "gameCapture", "windowCapture", "camera", "microphone", "desktopAudio", "applicationAudio", "image", "mediaFile", "colorFill", "overlay", "browser"];
export const WINDOW_KINDS: SourceKind[] = ["gameCapture", "windowCapture", "applicationAudio"];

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

export function useWindows(active: boolean) {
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

export function WindowPicker({ id, label, value, onChange, windows, hint, disabled }: {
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

export function useOverlays(active: boolean) {
  const { backend } = useReadyApp();
  const [list, setList] = useState<OverlaySummary[] | null>(null);
  useEffect(() => {
    if (!active) return;
    setList(null);
    backend.listOverlays().then(setList).catch(() => setList([]));
  }, [backend, active]);
  return list;
}

export function hexToRgba(hex: string) {
  return ((parseInt(hex.slice(1), 16) << 8) | 0xff) >>> 0;
}

export function deviceIdOf(s: SourceSpec): string | null {
  return "deviceId" in s ? s.deviceId : null;
}

export function withDevice(s: SourceSpec, id: string | null): SourceSpec {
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

export function useDevices(kind: DeviceKind | undefined) {
  const { backend } = useReadyApp();
  const [devices, setDevices] = useState<Device[] | null>(null);
  useEffect(() => {
    if (!kind) return;
    setDevices(null);
    backend.listDevices(kind).then(setDevices).catch(() => setDevices([]));
  }, [backend, kind]);
  return devices;
}
