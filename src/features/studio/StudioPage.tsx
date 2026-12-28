import { Camera, Mic, Monitor } from "lucide-react";
import { useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, Notice, PageHeader } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Device, DeviceKind, EngineCapabilities } from "../../lib/types";
import { SceneEditor } from "./SceneEditor";
import { TestStreamCard } from "./TestStreamCard";

const CAPABILITY_LABELS: [keyof Omit<EngineCapabilities, "hardwareEncoders">, string][] = [
  ["cameraCapture", "Camera capture"],
  ["displayCapture", "Display capture"],
  ["windowCapture", "Window capture"],
  ["gameCapture", "Game capture"],
  ["audioInput", "Microphone input"],
  ["audioOutputCapture", "Desktop audio"],
  ["applicationAudioCapture", "Per-application audio"],
  ["rtmpOutput", "RTMP output"],
  ["recording", "Recording"],
  ["replayBuffer", "Replay buffer"],
];

const PROBES: { kind: DeviceKind; label: string; icon: typeof Camera }[] = [
  { kind: "camera", label: "Cameras", icon: Camera },
  { kind: "microphone", label: "Microphones", icon: Mic },
  { kind: "display", label: "Displays", icon: Monitor },
];

export function StudioPage() {
  const { engine, backend, isPro } = useReadyApp();
  const [results, setResults] = useState<Partial<Record<DeviceKind, Device[] | string>>>({});
  const [busy, setBusy] = useState<DeviceKind | null>(null);

  async function probe(kind: DeviceKind) {
    setBusy(kind);
    try {
      const devices = await backend.listDevices(kind);
      setResults((r) => ({ ...r, [kind]: devices }));
    } catch (e) {
      setResults((r) => ({ ...r, [kind]: toBackendError(e).message }));
    } finally {
      setBusy(null);
    }
  }

  return (
    <div>
      <PageHeader
        title="Studio"
        description="Build scenes from your display, camera, microphone and images. The active scene is what you stream. The preview shows exactly what goes out."
      />
      {engine.state === "initializing" && (
        <Notice title="Starting the media engine…" className="mb-4">This usually takes a few seconds.</Notice>
      )}
      {(engine.state === "notInstalled" || engine.state === "failed") && (
        <Notice tone="warning" title="The media engine is not available" className="mb-4">
          {engine.state === "notInstalled" ? engine.reason : engine.message} Rogue Studio will not show a pretend preview or invented device list
          in the meantime.
        </Notice>
      )}
      <SceneEditor />
      <div className="mt-4 grid grid-cols-1 gap-4 lg:grid-cols-2">
        {engine.state === "ready" && engine.capabilities.rtmpOutput && <TestStreamCard />}
        <Card title="Device discovery" description="Asks the media engine for real devices on this computer.">
          <ul className="space-y-3">
            {PROBES.map(({ kind, label, icon: Icon }) => {
              const r = results[kind];
              return (
                <li key={kind} className="flex items-start gap-3">
                  <Icon className="mt-1.5 size-4 text-muted" aria-hidden />
                  <div className="min-w-0 flex-1">
                    <p className="text-sm font-medium">{label}</p>
                    {r === undefined ? (
                      <p className="text-xs text-muted">Not checked yet.</p>
                    ) : typeof r === "string" ? (
                      <p className="text-xs text-warning">{r}</p>
                    ) : r.length === 0 ? (
                      <p className="text-xs text-muted">None found.</p>
                    ) : (
                      <ul className="text-xs text-muted">
                        {r.map((d) => (
                          <li key={d.id}>
                            {d.name} {d.isDefault && <Badge tone="accent">Default</Badge>}
                          </li>
                        ))}
                      </ul>
                    )}
                  </div>
                  <Button size="sm" busy={busy === kind} onClick={() => probe(kind)}>
                    Check
                  </Button>
                </li>
              );
            })}
          </ul>
        </Card>

        <Card title="Engine" description={isPro ? `id: ${engine.engineId}` : undefined}>
          <dl className="grid grid-cols-2 gap-x-4 gap-y-1.5 text-sm">
            {CAPABILITY_LABELS.map(([key, label]) => (
              <div key={key} className="flex items-center justify-between gap-2">
                <dt className="text-muted">{label}</dt>
                <dd>{engine.capabilities[key] ? <Badge tone="success">Yes</Badge> : <Badge>No</Badge>}</dd>
              </div>
            ))}
          </dl>
          {isPro && (
            <p className="mt-3 border-t border-line pt-3 text-xs text-muted">
              Hardware encoders: {engine.capabilities.hardwareEncoders.length ? engine.capabilities.hardwareEncoders.join(", ") : "none reported"}
              {engine.license && ` · Licence: ${engine.license}`}
            </p>
          )}
        </Card>
      </div>
    </div>
  );
}
