import { ArrowLeft } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog, Field, Notice, Segmented, Select, Spinner, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { SourceKind, SourceSpec } from "../../lib/types";
import { fileTitle } from "./FileField";
import { NEW_PAGE, PageFields, pageAddress, pageName } from "./PageFields";
import { KIND_META, KIND_ORDER, WINDOW_KINDS, WindowPicker, hexToRgba, useDevices, useOverlays, useWindows, windowLabel } from "./sourceKinds";

/**
 * Two steps: what (big buttons), then which one. An image, video or sound
 * needs only the file window, and may be more than one file.
 */
export function AddSourceDialog({ open, onClose, onAdd }: { open: boolean; onClose: () => void; onAdd: (s: SourceSpec, name?: string) => Promise<void> }) {
  const { backend, navigate, engine } = useReadyApp();
  const [picked, setPicked] = useState<SourceKind | null>(null);
  const kind = picked ?? "display";
  const [deviceId, setDeviceId] = useState("");
  const [color, setColor] = useState("#1a0c34");
  const [page, setPage] = useState(NEW_PAGE);
  const [nameInput, setName] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const meta = KIND_META[kind];
  const devices = useDevices(open && picked ? meta.device : undefined);
  const overlays = useOverlays(open && picked === "overlay");
  const [overlayId, setOverlayId] = useState("");
  const windows = useWindows(open && picked !== null && WINDOW_KINDS.includes(picked));
  const [windowId, setWindowId] = useState("");
  const [anyGame, setAnyGame] = useState<"any" | "window">("any");
  const [cursor, setCursor] = useState(false);
  const available = (k: SourceKind) => !KIND_META[k].needs || engine.capabilities[KIND_META[k].needs!];

  useEffect(() => {
    if (open) {
      setPicked(null);
      setError(null);
      setName("");
    }
  }, [open]);
  useEffect(() => {
    setDeviceId("");
    setWindowId("");
    setPage(NEW_PAGE);
    setError(null);
    setCursor(kind === "windowCapture");
  }, [kind]);

  async function choose(k: SourceKind) {
    if (k !== "image" && k !== "mediaFile") return setPicked(k);
    setError(null);
    setBusy(true);
    try {
      const paths = await backend.pickFiles(k === "image" ? "image" : "media");
      for (const path of paths) await onAdd(k === "image" ? { kind: k, path } : { kind: k, path, looping: true }, fileTitle(path));
      if (paths.length) onClose();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }

  async function submit() {
    let spec: SourceSpec;
    let name = nameInput;
    if (kind === "camera") {
      const id = deviceId || devices?.[0]?.id;
      if (!id) return setError("No camera was found. Connect one and try again.");
      spec = { kind, deviceId: id };
    } else if (kind === "display" || kind === "microphone" || kind === "desktopAudio") {
      spec = { kind, deviceId: deviceId || null };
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
    } else if (kind === "browser") {
      spec = { ...page, url: pageAddress(page.url) };
      if (!spec.url) return setError("Paste the address of the page.");
      if (!name.trim()) name = pageName(spec.url);
    } else {
      spec = { kind: "colorFill", rgba: hexToRgba(color) };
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
      title={picked ? `Add ${KIND_META[picked].label.toLowerCase()}` : "What do you want to add?"}
      onClose={onClose}
      footer={
        picked && (
          <>
            <Button variant="ghost" className="mr-auto" icon={<ArrowLeft className="size-3.5" />} onClick={() => setPicked(null)}>Back</Button>
            <Button variant="ghost" onClick={onClose}>Cancel</Button>
            <Button variant="primary" busy={busy} onClick={submit}>Add</Button>
          </>
        )
      }
    >
      {!picked ? (
        <>
          <div className="grid grid-cols-2 gap-2">
            {KIND_ORDER.map((k) => {
              const { label, icon: Icon, hint, unavailable } = KIND_META[k];
              const ok = available(k);
              return (
                <button
                  key={k}
                  type="button"
                  disabled={!ok || busy}
                  aria-label={ok ? label : `${label} (${unavailable})`}
                  onClick={() => void choose(k)}
                  className="flex items-start gap-3 rounded-md border border-line px-3 py-2.5 text-left hover:border-accent hover:bg-panel-2 disabled:cursor-not-allowed disabled:opacity-45 disabled:hover:border-line disabled:hover:bg-transparent"
                >
                  <Icon className="mt-0.5 size-5 shrink-0 text-accent-bright" aria-hidden />
                  <span className="min-w-0">
                    <span className="block text-sm font-medium">{label}</span>
                    <span className="block text-xs text-muted">{ok ? hint : unavailable}</span>
                  </span>
                </button>
              );
            })}
          </div>
          <p className="text-xs text-muted">Tip: you can also drop images, videos and sounds from your computer onto the window.</p>
          {error && <p role="alert" className="text-sm text-danger">{error}</p>}
        </>
      ) : (
        <>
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
      {kind === "browser" && <PageFields value={NEW_PAGE} onChange={setPage} />}
      {kind === "colorFill" && (
        <Field label="Colour" htmlFor="as-color">
          <input id="as-color" type="color" value={color} onChange={(e) => setColor(e.target.value)} className="h-9 w-20 rounded border border-line-strong bg-bg" />
        </Field>
      )}
      <Field label="Name (optional)" htmlFor="as-name">
        <TextInput id="as-name" value={nameInput} maxLength={64} placeholder={meta.label} onChange={(e) => setName(e.target.value)} />
      </Field>
      {error && <p role="alert" className="text-sm text-danger">{error}</p>}
        </>
      )}
    </Dialog>
  );
}
