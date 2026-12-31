import { KeyRound, Pencil, Plus, Radio, Square, Trash2 } from "lucide-react";
import { useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, Dialog, Notice, PageHeader, Spinner, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Destination } from "../../lib/types";
import { DestinationDialog } from "./DestinationDialog";
import { DestinationHealth } from "./DestinationHealth";
import { EndStreamDialog } from "./goLive";
import { isRunning, useLive } from "./LiveContext";

function host(url: string) {
  return url.replace(/^rtmps?:\/\//i, "").split("/")[0];
}

export function DestinationsPage() {
  const { backend, engine } = useReadyApp();
  const live = useLive();
  const [dialog, setDialog] = useState<{ editing: Destination | null } | null>(null);
  const [removing, setRemoving] = useState<Destination | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [ending, setEnding] = useState(false);

  if (!live.destinations) return <Spinner label="Loading destinations…" />;
  const list = live.destinations;
  const liveOf = (id: string) => live.status?.destinations.find((d) => d.id === id);
  const runningIds = list.filter((d) => {
    const l = liveOf(d.id);
    return l && isRunning(l.stats.state);
  });
  const enabled = list.filter((d) => d.enabled);
  const ready = engine.state === "ready";

  async function act(fn: () => Promise<Destination[]>) {
    setError(null);
    try {
      live.setDestinations(await fn());
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  return (
    <div className="space-y-5">
      <EndStreamDialog open={ending} onClose={() => setEnding(false)} />
      <PageHeader
        title="Destinations"
        description="Where your stream goes. Every switched-on destination goes live together; each one connects, reconnects and reports its health on its own."
        actions={
          <>
            {runningIds.length > 0 ? (
              <Button variant="danger" icon={<Square className="size-4" />} busy={live.busy} onClick={() => setEnding(true)}>
                End stream on all
              </Button>
            ) : (
              <Button
                variant="primary"
                icon={<Radio className="size-4" />}
                busy={live.busy}
                disabled={!ready || enabled.length === 0}
                title={!ready ? "Needs the media engine." : enabled.length === 0 ? "Switch on at least one destination." : undefined}
                onClick={() => void live.goLive()}
              >
                {enabled.length > 0 ? `Go live on ${enabled.length}` : "Go live"}
              </Button>
            )}
            <Button icon={<Plus className="size-4" />} onClick={() => setDialog({ editing: null })}>
              Add destination
            </Button>
          </>
        }
      />

      {(error ?? live.error) && (
        <Notice tone="danger" title="Something went wrong">
          {error ?? live.error}
        </Notice>
      )}
      {live.failures.length > 0 && (
        <Notice tone="warning" title="Some destinations did not start">
          {live.failures.map(([name, why]) => (
            <span key={name} className="block">
              {name}: {why}
            </span>
          ))}
        </Notice>
      )}

      {list.length === 0 ? (
        <Card>
          <div className="py-8 text-center">
            <p className="text-sm text-fg">No destinations yet.</p>
            <p className="mx-auto mt-1 max-w-md text-xs text-muted">
              Add Twitch, YouTube, Kick, Facebook, TikTok or any RTMP/RTMPS server. You need the stream key from each platform's dashboard.
            </p>
            <Button className="mt-4" variant="primary" icon={<Plus className="size-4" />} onClick={() => setDialog({ editing: null })}>
              Add your first destination
            </Button>
          </div>
        </Card>
      ) : (
        <ul className="space-y-3" aria-label="Destinations">
          {list.map((d) => {
            const l = liveOf(d.id);
            const on = !!l && isRunning(l.stats.state);
            const platform = live.platforms.find((p) => p.id === d.platform)?.name ?? d.platform;
            return (
              <li key={d.id} aria-label={d.name} className="rounded-lg border border-line bg-panel p-4">
                <div className="flex items-start gap-4">
                  <div className="min-w-0 flex-1">
                    <div className="flex items-center gap-2">
                      <h2 className="truncate text-sm font-semibold text-fg">{d.name}</h2>
                      <Badge>{platform}</Badge>
                      {d.hasKey ? (
                        <Badge tone="success">
                          <KeyRound className="size-3" aria-hidden /> Key saved securely
                        </Badge>
                      ) : (
                        <Badge tone="danger">No stream key</Badge>
                      )}
                    </div>
                    <p className="mt-1 font-mono text-xs text-muted">
                      {host(d.serverUrl)} · {d.videoBitrateKbps.toLocaleString()} kbps
                    </p>
                  </div>
                  <div className="w-52 shrink-0">
                    <Toggle checked={d.enabled} label="Include in Go Live" onChange={(v) => void act(() => backend.setDestinationEnabled(d.id, v))} />
                  </div>
                </div>
                {l && l.stats.state !== "idle" && (
                  <div className="mt-3 border-t border-line pt-3">
                    <DestinationHealth live={l} />
                  </div>
                )}
                <div className="mt-3 flex gap-2">
                  {on ? (
                    <Button size="sm" variant="danger" icon={<Square className="size-3.5" />} onClick={() => void live.endLive([d.id])}>
                      Stop this one
                    </Button>
                  ) : (
                    <Button size="sm" disabled={!ready || !d.hasKey || live.busy} icon={<Radio className="size-3.5" />} onClick={() => void live.goLive([d.id])}>
                      {runningIds.length > 0 ? "Add to stream" : "Go live here only"}
                    </Button>
                  )}
                  <Button size="sm" variant="ghost" disabled={on} title={on ? "Stop it first." : undefined} icon={<Pencil className="size-3.5" />} onClick={() => setDialog({ editing: d })}>
                    Edit
                  </Button>
                  <Button size="sm" variant="ghost" disabled={on} title={on ? "Stop it first." : undefined} icon={<Trash2 className="size-3.5" />} onClick={() => setRemoving(d)}>
                    Remove
                  </Button>
                </div>
              </li>
            );
          })}
        </ul>
      )}

      <DestinationDialog open={!!dialog} editing={dialog?.editing ?? null} onClose={() => setDialog(null)} />
      <Dialog
        open={!!removing}
        title="Remove destination?"
        onClose={() => setRemoving(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setRemoving(null)}>
              Cancel
            </Button>
            <Button
              variant="danger"
              onClick={() => {
                const d = removing!;
                setRemoving(null);
                void act(() => backend.deleteDestination(d.id));
              }}
            >
              Remove
            </Button>
          </>
        }
      >
        <p>
          {removing?.name} and its saved stream key will be deleted from this computer. Your account on {removing && (live.platforms.find((p) => p.id === removing.platform)?.name ?? removing.platform)} is not affected.
        </p>
      </Dialog>
    </div>
  );
}
