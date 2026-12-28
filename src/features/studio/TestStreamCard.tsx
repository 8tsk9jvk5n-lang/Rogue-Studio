import { Radio, Square } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, Field, KeyValue, Notice, Select, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import { formatBytes } from "../../lib/format";
import type { OutputStats } from "../../lib/types";
import { whileVisible } from "../../lib/visible";

function formatUptime(ms: number | null) {
  if (ms == null) return "—";
  const s = Math.floor(ms / 1000);
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return `${h > 0 ? `${h}:` : ""}${String(m).padStart(h > 0 ? 2 : 1, "0")}:${String(s % 60).padStart(2, "0")}`;
}

export function stateBadge(stats: OutputStats | null) {
  switch (stats?.state) {
    case "live":
      return <Badge tone="danger">● Live</Badge>;
    case "connecting":
      return <Badge tone="warning">Connecting…</Badge>;
    case "reconnecting":
      return <Badge tone="warning">Reconnecting…</Badge>;
    case "stopped":
      return <Badge tone="danger">Stopped</Badge>;
    default:
      return <Badge>Offline</Badge>;
  }
}

/**
 * Sends the active scene to one custom RTMP server. The stream key is held only in this form's memory and sent to the
 * backend for this stream; it is not saved. Saved, multi-platform
 * destinations arrive in Milestone 4.
 */
export function TestStreamCard() {
  const { backend, engine, isPro } = useReadyApp();
  const [serverUrl, setServerUrl] = useState("");
  const [streamKey, setStreamKey] = useState("");
  const [bitrate, setBitrate] = useState(4500);
  const [encoder, setEncoder] = useState("");
  const [stats, setStats] = useState<OutputStats | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  const active = stats?.state === "live" || stats?.state === "connecting" || stats?.state === "reconnecting";

  useEffect(() => {
    backend.getStreamStats().then(setStats).catch(() => {});
  }, [backend]);

  // Poll once per second while a stream exists.
  useEffect(() => {
    if (!active) return;
    return whileVisible(() => {
      backend.getStreamStats().then(setStats).catch((e) => setError(toBackendError(e).message));
    }, 1000);
  }, [active, backend]);

  async function start(e?: FormEvent) {
    e?.preventDefault();
    setBusy(true);
    setError(null);
    try {
      await backend.startStream({
        serverUrl: serverUrl.trim(),
        streamKey: streamKey.trim(),
        videoBitrateKbps: bitrate,
        videoEncoder: encoder || null,
      });
      setStats(await backend.getStreamStats());
    } catch (err) {
      setError(toBackendError(err).message);
    } finally {
      setBusy(false);
    }
  }

  async function stop() {
    setBusy(true);
    try {
      await backend.stopStream();
      setStats(await backend.getStreamStats());
    } catch (err) {
      setError(toBackendError(err).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <Card
      title={<span className="flex items-center gap-2">Test stream {stateBadge(stats)}</span>}
      description="Streams your active scene to any RTMP server, for example your Twitch or YouTube ingest. The key is used for this stream only and is not saved."
      className="lg:col-span-2"
    >
      <form onSubmit={start} className="grid grid-cols-1 gap-4 lg:grid-cols-2">
        <Field label="Server URL" htmlFor="ts-server" hint="Twitch: rtmp://live.twitch.tv/app · YouTube: rtmp://a.rtmp.youtube.com/live2">
          <TextInput id="ts-server" disabled={active} placeholder="rtmp://…" value={serverUrl} onChange={(e) => setServerUrl(e.target.value)} />
        </Field>
        <Field label="Stream key" htmlFor="ts-key" hint="Anyone with this key can stream to your channel.">
          <TextInput id="ts-key" type="password" autoComplete="off" disabled={active} value={streamKey} onChange={(e) => setStreamKey(e.target.value)} />
        </Field>
        <div className="flex gap-4">
          <Field label="Video bitrate (kbps)" htmlFor="ts-bitrate" hint="6000 is Twitch's usual ceiling.">
            <TextInput id="ts-bitrate" type="number" min={300} max={51000} step={100} className="w-32 font-mono" disabled={active}
              value={bitrate} onChange={(e) => setBitrate(Math.round(Number(e.target.value) || 0))} />
          </Field>
          {isPro && (
            <Field label="Video encoder" htmlFor="ts-encoder">
              <Select id="ts-encoder" className="w-48" disabled={active} value={encoder} onChange={(e) => setEncoder(e.target.value)}
                options={[{ value: "", label: "Best available" }, ...engine.capabilities.videoEncoders.map((e) => ({ value: e, label: e }))]} />
            </Field>
          )}
        </div>

        <div className="flex items-center gap-3 lg:col-span-2">
          {active ? (
            <Button variant="danger" icon={<Square className="size-3.5" />} busy={busy} onClick={stop}>Stop stream</Button>
          ) : (
            <Button type="submit" variant="primary" icon={<Radio className="size-4" />} busy={busy}>Start test stream</Button>
          )}
          {error && <p role="alert" className="text-sm text-danger">{error}</p>}
        </div>
      </form>

      {stats?.state === "stopped" && stats.error && (
        <Notice tone="danger" title="The stream stopped" className="mt-4">{stats.error}</Notice>
      )}
      {stats && stats.state !== "idle" && stats.state !== "stopped" && (
        <div className="mt-4 rounded-md border border-line bg-bg p-3">
          <KeyValue
            rows={[
              ["Bitrate", stats.bitrateKbps != null ? `${Math.round(stats.bitrateKbps).toLocaleString()} kbps` : "measuring…"],
              ["Dropped frames", `${stats.droppedFrames.toLocaleString()} of ${stats.totalFrames.toLocaleString()}`],
              ["Sent", formatBytes(stats.totalBytes)],
              ["Uptime", formatUptime(stats.uptimeMs)],
              ["Encoder", stats.videoEncoder ?? "—"],
            ]}
          />
        </div>
      )}
    </Card>
  );
}
