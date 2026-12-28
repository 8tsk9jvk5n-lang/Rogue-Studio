import { Eye, EyeOff } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog, Field, Notice, Select, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Destination, DestinationInput, Platform } from "../../lib/types";
import { useLive } from "./LiveContext";

const OTHER = "__other";

function blank(platform: Platform, name: string, url: string): DestinationInput {
  return {
    name,
    platform,
    serverUrl: url,
    enabled: true,
    videoBitrateKbps: platform === "twitch" ? 6000 : 4500,
    audioBitrateKbps: 160,
    keyframeSec: 2,
    videoEncoder: null,
    reconnectRetries: 20,
    reconnectDelaySec: 2,
  };
}

/** Add or edit a destination. The key is sent once to the keychain and never shown again. */
export function DestinationDialog({ open, editing, onClose }: { open: boolean; editing: Destination | null; onClose: () => void }) {
  const { backend, engine, isPro } = useReadyApp();
  const { platforms, setDestinations } = useLive();
  const [form, setForm] = useState<DestinationInput>(() => blank("twitch", "Twitch", "rtmp://live.twitch.tv/app"));
  const [server, setServer] = useState("");
  const [key, setKey] = useState("");
  const [showKey, setShowKey] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const info = platforms.find((p) => p.id === form.platform);
  const errorRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (error) errorRef.current?.scrollIntoView?.({ block: "nearest" });
  }, [error]);

  useEffect(() => {
    if (!open) return;
    setKey("");
    setShowKey(false);
    setError(null);
    if (editing) {
      const { id: _id, hasKey: _k, ...input } = editing;
      setForm(input);
      const preset = platforms.find((p) => p.id === editing.platform)?.servers.find(([, u]) => u === editing.serverUrl);
      setServer(preset ? preset[1] : OTHER);
    } else {
      const first = platforms[0];
      const url = first?.servers[0]?.[1] ?? "";
      setForm(blank(first?.id ?? "custom", first?.name ?? "", url));
      setServer(url || OTHER);
    }
  }, [open, editing, platforms]);

  function pickPlatform(id: Platform) {
    const p = platforms.find((x) => x.id === id);
    const url = p?.servers[0]?.[1] ?? "";
    setServer(url || OTHER);
    setForm((f) => ({ ...blank(id, p?.name ?? f.name, url), name: platforms.some((x) => x.name === f.name) || !f.name ? (p?.name ?? "") : f.name }));
  }

  const set = <K extends keyof DestinationInput>(k: K, v: DestinationInput[K]) => setForm((f) => ({ ...f, [k]: v }));

  async function submit(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    try {
      const list = editing ? await backend.updateDestination(editing.id, form, key || null) : await backend.createDestination(form, key);
      setDestinations(list);
      setKey("");
      onClose();
    } catch (err) {
      setError(toBackendError(err).message);
    } finally {
      setBusy(false);
    }
  }

  const overMax = info?.suggestedMaxKbps != null && form.videoBitrateKbps > info.suggestedMaxKbps;
  const encoders = engine.capabilities.videoEncoders;

  return (
    <Dialog
      open={open}
      title={editing ? `Edit ${editing.name}` : "Add destination"}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" type="submit" form="destination-form" busy={busy}>
            {editing ? "Save" : "Add destination"}
          </Button>
        </>
      }
    >
      <form id="destination-form" onSubmit={submit} className="space-y-4">
        <Field label="Platform" htmlFor="dest-platform">
          <Select id="dest-platform" value={form.platform} onChange={(e) => pickPlatform(e.target.value as Platform)} options={platforms.map((p) => ({ value: p.id, label: p.name }))} />
        </Field>
        <Field label="Name" htmlFor="dest-name">
          <TextInput id="dest-name" value={form.name} maxLength={64} onChange={(e) => set("name", e.target.value)} />
        </Field>
        {info && info.servers.length > 0 && (
          <Field label="Server" htmlFor="dest-server">
            <Select
              id="dest-server"
              value={server}
              onChange={(e) => {
                setServer(e.target.value);
                if (e.target.value !== OTHER) set("serverUrl", e.target.value);
              }}
              options={[...info.servers.map(([label, url]) => ({ value: url, label })), { value: OTHER, label: "Other server…" }]}
            />
          </Field>
        )}
        {(server === OTHER || !info?.servers.length) && (
          <Field label="Server URL" htmlFor="dest-url" hint="Starts with rtmp:// or rtmps://">
            <TextInput id="dest-url" value={form.serverUrl} placeholder="rtmps://…" onChange={(e) => set("serverUrl", e.target.value)} autoComplete="off" spellCheck={false} />
          </Field>
        )}
        <Field label="Stream key" htmlFor="dest-key" hint={info?.keyHelp}>
          <div className="flex gap-2">
            <TextInput
              id="dest-key"
              type={showKey ? "text" : "password"}
              value={key}
              placeholder={editing?.hasKey ? "Saved. Leave empty to keep it" : "Paste your stream key"}
              onChange={(e) => setKey(e.target.value)}
              autoComplete="off"
              spellCheck={false}
            />
            <Button variant="ghost" aria-label={showKey ? "Hide stream key" : "Show stream key"} onClick={() => setShowKey((v) => !v)} icon={showKey ? <EyeOff className="size-4" /> : <Eye className="size-4" />} />
          </div>
        </Field>
        <p className="text-xs text-muted">The key is saved in your system's secure credential store, never in Rogue Studio's files or logs.</p>
        {info && info.id !== "custom" && <p className="text-xs text-faint">Sign in with {info.name}: not available yet. {info.signIn}</p>}
        <Field label="Video bitrate (kbps)" htmlFor="dest-bitrate" hint={overMax ? `${info?.name} recommends at most ${info?.suggestedMaxKbps?.toLocaleString()} kbps.` : "Destinations with the same bitrate share one encoder."}>
          <TextInput id="dest-bitrate" type="number" min={300} max={51000} step={100} value={form.videoBitrateKbps} onChange={(e) => set("videoBitrateKbps", Number(e.target.value))} />
        </Field>
        {isPro && (
          <div className="grid grid-cols-2 gap-3">
            <Field label="Audio bitrate (kbps)" htmlFor="dest-abitrate">
              <Select id="dest-abitrate" value={String(form.audioBitrateKbps)} onChange={(e) => set("audioBitrateKbps", Number(e.target.value))} options={[96, 128, 160, 192, 256, 320].map((v) => ({ value: String(v), label: String(v) }))} />
            </Field>
            <Field label="Keyframe interval (s)" htmlFor="dest-keyint">
              <TextInput id="dest-keyint" type="number" min={1} max={10} value={form.keyframeSec} onChange={(e) => set("keyframeSec", Number(e.target.value))} />
            </Field>
            <Field label="Video encoder" htmlFor="dest-encoder">
              <Select id="dest-encoder" value={form.videoEncoder ?? ""} onChange={(e) => set("videoEncoder", e.target.value || null)} options={[{ value: "", label: "Automatic (hardware first)" }, ...encoders.map((e) => ({ value: e, label: e }))]} />
            </Field>
            <Field label="Reconnect attempts" htmlFor="dest-retries" hint={`First retry after ${form.reconnectDelaySec} s, then slower`}>
              <TextInput id="dest-retries" type="number" min={0} max={100} value={form.reconnectRetries} onChange={(e) => set("reconnectRetries", Number(e.target.value))} />
            </Field>
            <Field label="Reconnect delay (s)" htmlFor="dest-delay">
              <TextInput id="dest-delay" type="number" min={1} max={60} value={form.reconnectDelaySec} onChange={(e) => set("reconnectDelaySec", Number(e.target.value))} />
            </Field>
          </div>
        )}
        {error && (
          <div ref={errorRef}>
            <Notice tone="danger" title="Not saved">
              {error}
            </Notice>
          </div>
        )}
      </form>
    </Dialog>
  );
}
