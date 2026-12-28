import { ExternalLink, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Field, Notice, PageHeader, Select, Spinner, StatusDot, TextInput, Toggle, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { IntegrationInfo, IntegrationStatus, IntegrationsOverview, StreamDeckOverview } from "../../lib/types";
import { DEFAULT_TEMPLATES } from "../overlays/widgets";
import { GROUPS, SERVICES, type PageId } from "./services";
import { keepSame, whileVisible } from "../../lib/visible";

type Tone = "neutral" | "success" | "warning" | "danger";

function statusText(s: IntegrationStatus): { tone: Tone; text: string } {
  switch (s.state) {
    case "off":
      return { tone: "neutral", text: "Off" };
    case "connecting":
      return { tone: "warning", text: "Connecting…" };
    case "connected":
      return { tone: "success", text: s.detail ? `Connected: ${s.detail}` : "Connected" };
    case "retrying":
      return { tone: "warning", text: s.inSecs > 0 ? `${s.reason} Trying again in ${s.inSecs} s.` : s.reason };
    case "failed":
      return { tone: "danger", text: s.error };
  }
}

/** Settings from the service's own field list. Secrets are write-only. */
function SettingsForm({ info, onSave }: { info: IntegrationInfo; onSave: (options: Record<string, string>, secrets: Record<string, string | null>) => Promise<void> }) {
  const [options, setOptions] = useState(info.options);
  const [secrets, setSecrets] = useState<Record<string, string | null>>({});
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const typed = Object.fromEntries(Object.entries(secrets).filter(([, v]) => v !== ""));
  const dirty = Object.keys(typed).length > 0 || info.fields.some((f) => f.kind !== "secret" && (options[f.key] ?? "") !== (info.options[f.key] ?? ""));
  if (info.fields.length === 0) return null;

  async function save() {
    setBusy(true);
    setError(null);
    try {
      await onSave(options, typed);
      setSecrets({});
      setSaved(true);
      setTimeout(() => setSaved(false), 1500);
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <form
      className="space-y-3"
      aria-label={`${info.name} settings`}
      onSubmit={(e) => {
        e.preventDefault();
        if (dirty) void save();
      }}
    >
      {info.fields.map((f) => {
        const id = `int-${info.service}-${f.key}`;
        if (f.kind === "secret") {
          const set = info.secretsSet.includes(f.key) && secrets[f.key] !== null;
          return (
            <Field key={f.key} label={f.label} htmlFor={id} hint={[f.help, set ? "Saved in your system's keychain; type to replace it." : ""].filter(Boolean).join(" ")}>
              <div className="flex gap-1.5">
                <TextInput id={id} type="password" autoComplete="off" placeholder={set ? "••••••••" : ""} value={secrets[f.key] ?? ""} onChange={(e) => setSecrets({ ...secrets, [f.key]: e.target.value })} />
                {set && (
                  <Button variant="ghost" onClick={() => setSecrets({ ...secrets, [f.key]: null })}>
                    Remove
                  </Button>
                )}
              </div>
            </Field>
          );
        }
        const value = options[f.key] ?? "";
        const change = (v: string) => setOptions({ ...options, [f.key]: v });
        return (
          <Field key={f.key} label={f.label} htmlFor={id} hint={f.help || undefined}>
            {f.kind === "select" ? (
              <Select id={id} value={value} onChange={(e) => change(e.target.value)} options={f.options.map(([v, label]) => ({ value: v, label }))} />
            ) : (
              <TextInput id={id} value={value} maxLength={300} inputMode={f.kind === "port" ? "numeric" : undefined} onChange={(e) => change(e.target.value)} />
            )}
          </Field>
        );
      })}
      {error && <Notice tone="danger" title="Not saved">{error}</Notice>}
      <div className="flex items-center gap-2">
        <Button type="submit" variant="primary" size="sm" busy={busy} disabled={!dirty}>
          Save
        </Button>
        {saved && <span className="text-xs text-success">Saved</span>}
      </div>
    </form>
  );
}

function SignInPanel({ info, setData, onError }: { info: IntegrationInfo; setData: (d: IntegrationsOverview) => void; onError: (m: string) => void }) {
  const { backend } = useReadyApp();
  const [busy, setBusy] = useState(false);
  const signedIn = info.secretsSet.includes("token");
  const waiting = info.signIn?.state === "waiting" ? info.signIn : null;
  const start = async () => {
    setBusy(true);
    try {
      const s = await backend.integrationSignIn(info.service);
      setData(await backend.getIntegrations());
      if (s.state === "waiting") await backend.openExternal(s.url);
    } catch (e) {
      onError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  };
  if (waiting)
    return (
      <Notice title={`Approve Rogue Studio in your browser`}>
        <p>
          The page should show the code <strong className="font-mono text-fg">{waiting.code}</strong>. This page updates by itself.
        </p>
        <div className="mt-2 flex gap-2">
          <Button size="sm" icon={<ExternalLink size={13} />} onClick={() => backend.openExternal(waiting.url).catch((e) => onError(toBackendError(e).message))}>
            Open the page again
          </Button>
          <Button size="sm" variant="ghost" onClick={() => backend.integrationCancelSignIn(info.service).then(setData, () => {})}>
            Cancel
          </Button>
        </div>
      </Notice>
    );
  return (
    <div className="space-y-2">
      {info.signIn?.state === "failed" && <Notice tone="danger" title="Not signed in">{info.signIn.error}</Notice>}
      <div className="flex items-center gap-2">
        <Button variant={signedIn ? "secondary" : "primary"} busy={busy} onClick={start}>
          {signedIn ? "Sign in again" : `Sign in with ${info.name}`}
        </Button>
        {signedIn && (
          <Button variant="ghost" onClick={() => backend.integrationSignOut(info.service).then(setData, (e) => onError(toBackendError(e).message))}>
            Sign out
          </Button>
        )}
      </div>
    </div>
  );
}

function ServiceDetail({ info, setData }: { info: IntegrationInfo; setData: (d: IntegrationsOverview) => void }) {
  const { backend } = useReadyApp();
  const text = SERVICES[info.service];
  const st = statusText(info.status);
  const [error, setError] = useState<string | null>(null);
  const [tested, setTested] = useState(false);
  const run = (p: Promise<IntegrationsOverview>) =>
    p.then(
      (d) => {
        setData(d);
        setError(null);
      },
      (e) => setError(toBackendError(e).message),
    );
  const test = () =>
    backend.integrationTest(info.service).then(
      () => {
        setError(null);
        setTested(true);
        setTimeout(() => setTested(false), 2500);
      },
      (e) => setError(toBackendError(e).message),
    );
  return (
    <div className="max-w-2xl space-y-5">
      <div className="flex items-start justify-between gap-4">
        <div>
          <h2 className="text-base font-semibold">{text.name}</h2>
          <p className="mt-1 text-sm text-muted">{text.about}</p>
        </div>
        <Toggle label="On" checked={info.enabled} onChange={(on) => run(backend.setIntegrationEnabled(info.service, on))} />
      </div>
      <div className="flex items-start gap-2 text-sm" role="status" aria-label="Connection status">
        <span className="mt-1.5 flex">
          <StatusDot tone={st.tone} />
        </span>
        <span className={st.tone === "danger" ? "text-danger" : undefined}>{st.text}</span>
      </div>
      {error && <Notice tone="danger" title="That didn't work">{error}</Notice>}
      {info.hasSignIn && <SignInPanel info={info} setData={setData} onError={setError} />}
      <SettingsForm key={JSON.stringify([info.options, info.secretsSet])} info={info} onSave={async (o, s) => setData(await backend.saveIntegration(info.service, o, s))} />
      {text.gives.length > 0 && (
        <section>
          <h3 className="mb-1.5 text-xs font-semibold uppercase tracking-wide text-muted">Where to use it</h3>
          <ul className="list-disc space-y-1 pl-4 text-sm text-muted">
            {text.gives.map((g) => (
              <li key={g}>{g}</li>
            ))}
          </ul>
        </section>
      )}
      {text.test && (
        <div className="flex items-center gap-3 border-t border-line pt-4">
          <Button size="sm" onClick={test}>
            {text.test}
          </Button>
          <span className="text-xs text-muted">{tested ? "Sent." : info.service === "discord" ? "Posts to your channel." : "Goes through your overlays and workflows like a real one."}</span>
        </div>
      )}
    </div>
  );
}

function StreamDeckDetail({ deck, setDeck }: { deck: StreamDeckOverview; setDeck: (d: StreamDeckOverview) => void }) {
  const { backend } = useReadyApp();
  const [error, setError] = useState<string | null>(null);
  const [opened, setOpened] = useState(false);
  const install = () =>
    backend.installStreamDeckPlugin().then(
      () => {
        setError(null);
        setOpened(true);
      },
      (e) => setError(toBackendError(e).message),
    );
  return (
    <div className="max-w-2xl space-y-5">
      <div>
        <h2 className="text-base font-semibold">{SERVICES.streamDeck.name}</h2>
        <p className="mt-1 text-sm text-muted">{SERVICES.streamDeck.about}</p>
      </div>
      {!deck.supported && <Notice tone="info" title="Windows and macOS only">Elgato's Stream Deck app isn't available for this system.</Notice>}
      <section>
        <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">Set up</h3>
        <ol className="list-decimal space-y-2 pl-5 text-sm text-muted">
          <li>
            Install the plugin. The Stream Deck app (7.1 or later) opens and asks you to confirm.
            <div className="mt-2 flex items-center gap-3">
              <Button variant={deck.controllers.length ? "secondary" : "primary"} size="sm" onClick={install}>
                {deck.controllers.length ? "Install the plugin again" : "Install the Stream Deck plugin"}
              </Button>
              {opened && <span className="text-xs">Continue in the Stream Deck app.</span>}
            </div>
          </li>
          <li>In the Stream Deck app, drag keys from the "Rogue Studio" group onto your deck.</li>
          <li>Rogue Studio asks once whether the Stream Deck may connect. Press Allow if the numbers match.</li>
        </ol>
      </section>
      {error && <Notice tone="danger" title="The plugin wasn't installed">{error}</Notice>}
      <section>
        <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">Allowed devices</h3>
        {deck.controllers.length === 0 ? (
          <p className="text-sm text-muted">None yet.</p>
        ) : (
          <ul aria-label="Allowed devices" className="divide-y divide-line rounded-md border border-line">
            {deck.controllers.map((c) => (
              <li key={c.id} className="flex items-center gap-3 px-3 py-2 text-sm">
                <StatusDot tone={c.connected ? "success" : "neutral"} />
                <span className="flex-1">
                  {c.name}
                  <span className="block text-xs text-muted">{c.connected ? "Connected" : `Last seen ${new Date(c.lastSeen).toLocaleString()}`}</span>
                </span>
                <Button size="sm" variant="ghost" icon={<Trash2 size={13} />} onClick={() => backend.removeController(c.id).then(setDeck, (e) => setError(toBackendError(e).message))}>
                  Remove
                </Button>
              </li>
            ))}
          </ul>
        )}
      </section>
      <p className="text-xs text-muted">The connection stays on this computer. Ending a stream needs a long press unless you change that in the key's settings.</p>
    </div>
  );
}

function Recent({ data }: { data: IntegrationsOverview }) {
  if (data.recent.length === 0 && data.heartRate === null && !data.charity) return null;
  return (
    <section className="mt-8 max-w-2xl border-t border-line pt-4">
      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">Coming in now</h3>
      <div className="mb-2 flex flex-wrap gap-2">
        {data.heartRate !== null && <Badge tone="danger">Heart rate {data.heartRate} bpm</Badge>}
        {data.charity && (
          <Badge tone="success">
            {SERVICES[data.charity.service].name}: {data.charity.raised}
            {data.charity.goal && ` of ${data.charity.goal}`}
          </Badge>
        )}
      </div>
      <ol aria-label="Recent events" className="space-y-1 text-sm">
        {data.recent.slice(0, 8).map((a, i) => (
          <li key={`${a.atMs}-${i}`} className="flex gap-3">
            <time className="w-20 shrink-0 text-xs leading-5 text-faint tabular-nums">{new Date(a.atMs).toLocaleTimeString()}</time>
            <span className="min-w-0">
              {DEFAULT_TEMPLATES[a.kind].replace("{user}", a.user).replace("{amount}", a.amount)}
              {a.message && <span className="block truncate text-xs text-muted">{a.message}</span>}
            </span>
          </li>
        ))}
      </ol>
    </section>
  );
}

export function IntegrationsPage() {
  const { backend } = useReadyApp();
  const [data, setData] = useState<IntegrationsOverview | null>(null);
  const [deck, setDeck] = useState<StreamDeckOverview | null>(null);
  const [selected, setSelected] = useState<PageId>("streamDeck");
  const [error, setError] = useState<string | null>(null);
  const load = useCallback(() => void backend.getIntegrations().then((d) => setData((old) => keepSame(old, d)), (e) => setError(toBackendError(e).message)), [backend]);
  const loadDeck = useCallback(() => void backend.getStreamDeck().then(setDeck, (e) => setError(toBackendError(e).message)), [backend]);
  useEffect(() => {
    load();
    loadDeck();
    const off = [backend.onIntegrationsChanged(load), backend.onStreamDeckChanged(loadDeck)];
    return () => off.forEach((f) => f());
  }, [backend, load, loadDeck]);
  const heart = data?.heartRate != null;
  // The number moves every second; a light refresh keeps it current here.
  useEffect(() => {
    if (!heart) return;
    return whileVisible(load, 1500);
  }, [heart, load]);

  if (error && !data) return <Notice tone="danger" title="Integrations are unavailable">{error}</Notice>;
  if (!data || !deck) return <Spinner label="Loading…" />;
  const tone = (id: PageId): Tone => {
    if (id === "streamDeck") return deck.controllers.some((c) => c.connected) ? "success" : "neutral";
    const s = data.services.find((x) => x.service === id);
    return s ? statusText(s.status).tone : "neutral";
  };
  const info = data.services.find((s) => s.service === selected);
  return (
    <div>
      <PageHeader title="Integrations" description="Connect other apps and services. What they report can appear on overlays, start workflows and show up in chat replies." />
      <div className="grid gap-6 lg:grid-cols-[230px_minmax(0,1fr)]">
        <nav aria-label="Integrations" className="space-y-4">
          {GROUPS.map((g) => (
            <div key={g.title}>
              <h2 className="mb-1 px-2.5 text-xs font-medium text-faint">{g.title}</h2>
              {g.items.map((id) => (
                <button
                  key={id}
                  type="button"
                  aria-current={id === selected ? "true" : undefined}
                  onClick={() => setSelected(id)}
                  className={cx("flex w-full items-center gap-2.5 rounded-md px-2.5 py-1.5 text-left", id === selected ? "bg-accent/15" : "hover:bg-panel-2")}
                >
                  <StatusDot tone={tone(id)} />
                  <span className="min-w-0">
                    <span className="block truncate text-sm font-medium">{SERVICES[id].name}</span>
                    <span className="block truncate text-[11px] text-muted">{SERVICES[id].short}</span>
                  </span>
                </button>
              ))}
            </div>
          ))}
        </nav>
        <div className="min-w-0">
          {selected === "streamDeck" ? <StreamDeckDetail deck={deck} setDeck={setDeck} /> : info && <ServiceDetail key={info.service} info={info} setData={setData} />}
          <Recent data={data} />
        </div>
      </div>
    </div>
  );
}
