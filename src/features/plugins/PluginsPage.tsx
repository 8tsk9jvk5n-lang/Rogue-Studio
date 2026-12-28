import { FileUp, Package, Puzzle, RefreshCw, ShieldCheck, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Dialog, Field, Notice, PageHeader, Select, Spinner, StatusDot, TextInput, Toggle, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { PluginField, PluginGrant, PluginInfo, PluginInspection, PluginLogLine, PluginsOverview } from "../../lib/types";
import { keepSame, whileVisible } from "../../lib/visible";

type Risk = "low" | "medium" | "high";
const RISK_TONE: Record<Risk, "neutral" | "warning" | "danger"> = { low: "neutral", medium: "warning", high: "danger" };

function statusLabel(p: PluginInfo): { tone: "success" | "neutral" | "danger" | "warning"; text: string } {
  if (!p.enabled) return { tone: "neutral", text: "Off" };
  switch (p.status.state) {
    case "running":
      return { tone: "success", text: "Running" };
    case "starting":
      return { tone: "warning", text: "Starting…" };
    case "failed":
      return { tone: "danger", text: "Stopped by an error" };
    default:
      return { tone: "neutral", text: "Not running" };
  }
}

/** The permissions a plugin asks for (or has), in plain words. */
function PermissionList({ grant, permissions, highlight }: { grant: PluginGrant; permissions: PluginsOverview["permissions"]; highlight?: PluginGrant }) {
  if (grant.permissions.length === 0) return <p className="text-sm text-muted">Nothing: it can't read chat, change your stream or connect to the internet.</p>;
  return (
    <ul className="space-y-1.5" aria-label="Permissions">
      {grant.permissions.map((key) => {
        const p = permissions.find((x) => x.key === key);
        const isNew = highlight?.permissions.includes(key);
        return (
          <li key={key} className="flex items-start gap-2 text-sm">
            <Badge tone={RISK_TONE[p?.risk ?? "low"]} className="mt-0.5 shrink-0 font-mono text-[10px]">
              {key}
            </Badge>
            <span>
              {p?.description ?? key}
              {key === "network" && grant.network.length > 0 && <span className="block text-xs text-muted">Only: {grant.network.join(", ")}</span>}
              {isNew && highlight !== grant && <span className="ml-1 text-xs font-semibold text-warning">New</span>}
            </span>
          </li>
        );
      })}
    </ul>
  );
}

function SettingsForm({ plugin, onSave }: { plugin: PluginInfo; onSave: (values: Record<string, unknown>, secrets: Record<string, string | null>) => Promise<void> }) {
  const [values, setValues] = useState<Record<string, unknown>>(plugin.settings);
  const [secrets, setSecrets] = useState<Record<string, string | null>>({});
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const fields = plugin.manifest.settings;
  const dirty = JSON.stringify(values) !== JSON.stringify(plugin.settings) || Object.keys(secrets).length > 0;
  if (fields.length === 0) return <p className="text-sm text-muted">This plugin has no settings.</p>;

  const input = (f: PluginField) => {
    const id = `ps-${f.key}`;
    const v = values[f.key];
    switch (f.type) {
      case "toggle":
        return <Toggle key={f.key} label={f.label} description={f.help || undefined} checked={!!v} onChange={(c) => setValues({ ...values, [f.key]: c })} />;
      case "select":
        return (
          <Field key={f.key} label={f.label} htmlFor={id} hint={f.help || undefined}>
            <Select id={id} value={String(v ?? "")} onChange={(e) => setValues({ ...values, [f.key]: e.target.value })} options={f.options} />
          </Field>
        );
      case "secret": {
        const set = plugin.secretsSet.includes(f.key) && secrets[f.key] !== null;
        return (
          <Field key={f.key} label={f.label} htmlFor={id} hint={f.help || (set ? "Saved in your system's keychain. Type to replace it." : "Saved in your system's keychain, not in Rogue Studio's files.")}>
            <div className="flex gap-1.5">
              <TextInput id={id} type="password" autoComplete="off" placeholder={set ? "••••••••" : ""} value={secrets[f.key] ?? ""} onChange={(e) => setSecrets({ ...secrets, [f.key]: e.target.value })} />
              {set && (
                <Button size="sm" variant="ghost" onClick={() => setSecrets({ ...secrets, [f.key]: null })}>
                  Clear
                </Button>
              )}
            </div>
          </Field>
        );
      }
      default:
        return (
          <Field key={f.key} label={f.label} htmlFor={id} hint={f.help || undefined}>
            <TextInput
              id={id}
              type={f.type === "number" ? "number" : "text"}
              min={f.min ?? undefined}
              max={f.max ?? undefined}
              maxLength={f.maxLength ?? undefined}
              value={v === undefined || v === null ? "" : String(v)}
              onChange={(e) => setValues({ ...values, [f.key]: f.type === "number" ? (e.target.value === "" ? null : Number(e.target.value)) : e.target.value })}
            />
          </Field>
        );
    }
  };

  async function save() {
    setError(null);
    try {
      const clean = Object.fromEntries(Object.entries(secrets).map(([k, v]) => [k, v === "" ? undefined : v]).filter(([, v]) => v !== undefined));
      await onSave(values, clean as Record<string, string | null>);
      setSecrets({});
      setSaved(true);
      setTimeout(() => setSaved(false), 1500);
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  return (
    <div className="space-y-3">
      {fields.map(input)}
      {error && <Notice tone="danger" title="Settings not saved">{error}</Notice>}
      <div className="flex items-center gap-2">
        <Button size="sm" variant="primary" disabled={!dirty} onClick={save}>
          Save settings
        </Button>
        {saved && <span className="text-xs text-success">Saved</span>}
      </div>
    </div>
  );
}

function LogView({ id }: { id: string }) {
  const { backend } = useReadyApp();
  const [lines, setLines] = useState<PluginLogLine[]>([]);
  useEffect(() => {
    let alive = true;
    const load = () => backend.pluginLog(id).then((l) => alive && setLines((old) => keepSame(old, l)), () => {});
    void load();
    const off = backend.onPluginLog((e) => {
      if (e.plugin === id) void load();
    });
    const stop = whileVisible(load, 3000);
    return () => {
      alive = false;
      off();
      stop();
    };
  }, [backend, id]);
  return (
    <div>
      <div className="mb-1 flex items-center justify-between">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-muted">Log</h3>
        <button type="button" className="text-xs text-muted hover:text-fg" onClick={() => backend.clearPluginLog(id).then(() => setLines([]))}>
          Clear
        </button>
      </div>
      <ol aria-label="Plugin log" className="max-h-64 overflow-auto rounded-md border border-line bg-bg p-2 font-mono text-[11px] leading-relaxed">
        {lines.length === 0 && <li className="text-muted">Nothing logged yet.</li>}
        {lines.map((l, i) => (
          <li key={i} className={cx("whitespace-pre-wrap", l.level === "error" ? "text-danger" : l.level === "warn" ? "text-warning" : "text-fg")}>
            <span className="text-muted">{new Date(l.at).toLocaleTimeString()}</span> {l.message}
          </li>
        ))}
      </ol>
    </div>
  );
}

function PluginDetail({ plugin, data, setData, onUninstall }: { plugin: PluginInfo; data: PluginsOverview; setData: (d: PluginsOverview) => void; onUninstall: () => void }) {
  const { backend } = useReadyApp();
  const m = plugin.manifest;
  const st = statusLabel(plugin);
  const [error, setError] = useState<string | null>(null);
  const run = (f: () => Promise<PluginsOverview>) => f().then(setData, (e) => setError(toBackendError(e).message));
  return (
    <div className="space-y-5">
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <h2 className="text-lg font-semibold">{m.name}</h2>
          <p className="text-xs text-muted">
            {m.version}
            {m.author && ` · by ${m.author}`} · {m.id}
          </p>
          {m.description && <p className="mt-2 max-w-prose text-sm">{m.description}</p>}
          {m.homepage && <p className="mt-1 text-xs text-muted">{m.homepage}</p>}
        </div>
        <Toggle label="On" checked={plugin.enabled} onChange={(on) => run(() => backend.setPluginEnabled(m.id, on))} />
      </div>

      <div className="flex items-center gap-2 text-sm" role="status" aria-label="Plugin status">
        <StatusDot tone={st.tone} />
        <span>{st.text}</span>
        {plugin.enabled && (
          <Button size="sm" variant="ghost" icon={<RefreshCw size={14} />} onClick={() => run(() => backend.restartPlugin(m.id))}>
            Restart
          </Button>
        )}
      </div>
      {plugin.status.state === "failed" && (
        <Notice tone="danger" title="The plugin stopped">
          {plugin.status.message} The log below has details. Restart it, or turn it off.
        </Notice>
      )}
      {error && <Notice tone="danger" title="Plugin">{error}</Notice>}

      <section>
        <h3 className="mb-2 flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide text-muted">
          <ShieldCheck size={13} /> Allowed to
        </h3>
        <PermissionList grant={plugin.grant} permissions={data.permissions} />
        <p className="mt-2 text-xs text-muted">Plugins run in a sandbox: they can't read your files, open other apps or reach any other website.</p>
      </section>

      {(m.actions.length > 0 || m.triggers.length > 0 || m.widgets.length > 0) && (
        <section>
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">Adds</h3>
          <ul className="space-y-1 text-sm">
            {m.actions.map((a) => (
              <li key={`a-${a.id}`}>
                <Badge tone="accent">Step</Badge> {a.label} <span className="text-xs text-muted">(Automation › Add step)</span>
              </li>
            ))}
            {m.triggers.map((t) => (
              <li key={`t-${t.id}`}>
                <Badge tone="accent">Trigger</Badge> {t.label} <span className="text-xs text-muted">(Automation › Trigger)</span>
              </li>
            ))}
            {m.widgets.map((w) => (
              <li key={`w-${w.id}`}>
                <Badge tone="accent">Widget</Badge> {w.name} <span className="text-xs text-muted">(Overlays › Add widget)</span>
              </li>
            ))}
          </ul>
        </section>
      )}

      <section>
        <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">Settings</h3>
        <SettingsForm key={plugin.updatedAt} plugin={plugin} onSave={async (values, secrets) => setData(await backend.savePluginSettings(m.id, values, secrets))} />
      </section>

      <LogView id={m.id} />

      <div className="border-t border-line pt-4">
        <Button variant="danger" icon={<Trash2 size={14} />} onClick={onUninstall}>
          Uninstall
        </Button>
      </div>
    </div>
  );
}

function InstallDialog({ inspection, data, onClose, onInstalled }: { inspection: PluginInspection; data: PluginsOverview; onClose: () => void; onInstalled: (d: PluginsOverview, id: string) => void }) {
  const { backend } = useReadyApp();
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const m = inspection.manifest;
  const update = inspection.installedVersion !== null;
  const nothingNew = update && inspection.newPermissions.permissions.length === 0 && inspection.newPermissions.network.length === 0;
  async function install() {
    setBusy(true);
    setError(null);
    try {
      onInstalled(await backend.installPlugin(inspection.sha256), m.id);
    } catch (e) {
      setError(toBackendError(e).message);
      setBusy(false);
    }
  }
  return (
    <Dialog
      open
      title={update ? `Update ${m.name}?` : `Install ${m.name}?`}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" onClick={install} disabled={busy}>
            {update ? "Update" : "Install and allow"}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <div>
          <p className="text-sm font-medium">
            {m.name} {m.version}
            {m.author && <span className="font-normal text-muted"> · by {m.author}</span>}
          </p>
          {update && <p className="text-xs text-muted">Installed: {inspection.installedVersion}</p>}
          {m.description && <p className="mt-1 text-sm">{m.description}</p>}
        </div>
        <section>
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">{update ? "It will be allowed to" : "It asks to"}</h3>
          <PermissionList grant={inspection.requested} permissions={data.permissions} highlight={update ? inspection.newPermissions : undefined} />
          {nothingNew && <p className="mt-2 text-xs text-muted">No new permissions in this version.</p>}
        </section>
        <Notice tone="warning" title="Only install plugins from people you trust">
          The plugin runs in a sandbox and can't touch your files or other apps, but it can do everything listed above.
        </Notice>
        <p className="font-mono text-[10px] text-muted">
          {inspection.files} files · SHA-256 {inspection.sha256.slice(0, 16)}…
        </p>
        {error && <Notice tone="danger" title="Not installed">{error}</Notice>}
      </div>
    </Dialog>
  );
}

export function PluginsPage() {
  const { backend } = useReadyApp();
  const [data, setData] = useState<PluginsOverview | null>(null);
  const [selected, setSelected] = useState<string | null>(null);
  const [inspection, setInspection] = useState<PluginInspection | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [confirm, setConfirm] = useState<PluginInfo | null>(null);

  const load = useCallback(() => backend.listPlugins().then((d) => setData((old) => keepSame(old, d)), (e) => setError(toBackendError(e).message)), [backend]);
  useEffect(() => {
    void load();
    return whileVisible(load, 3000);
  }, [load]);
  useEffect(() => {
    if (data && !selected && data.plugins.length > 0) setSelected(data.plugins[0].manifest.id);
  }, [data, selected]);

  async function inspect(source: { path: string } | { example: string }) {
    setError(null);
    try {
      setInspection(await backend.inspectPlugin(source));
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  async function fromFile() {
    try {
      const path = await backend.pickFile("plugin");
      if (path) await inspect({ path });
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  if (!data) return <Spinner label="Loading plugins" />;
  const current = data.plugins.find((p) => p.manifest.id === selected) ?? null;

  return (
    <div>
      <PageHeader
        title="Plugins"
        description="Add features made by others. Plugins run in a sandbox and can only do what you allow when you install them."
        actions={
          <Button variant="primary" icon={<FileUp size={16} />} onClick={fromFile}>
            Install from file
          </Button>
        }
      />
      {error && (
        <Notice tone="danger" title="Plugin" className="mb-4">
          {error}
        </Notice>
      )}
      <div className="grid gap-5 lg:grid-cols-[260px_minmax(0,1fr)]">
        <div className="space-y-4">
          <nav aria-label="Installed plugins" className="space-y-1">
            {data.plugins.length === 0 && (
              <div className="flex flex-col items-center gap-2 rounded-md border border-dashed border-line-strong p-6 text-center">
                <Puzzle className="text-muted" size={24} />
                <p className="text-xs text-muted">No plugins yet. Try an example below.</p>
              </div>
            )}
            {data.plugins.map((p) => {
              const st = statusLabel(p);
              return (
                <button
                  key={p.manifest.id}
                  type="button"
                  aria-current={p.manifest.id === selected ? "true" : undefined}
                  onClick={() => setSelected(p.manifest.id)}
                  className={cx("flex w-full items-center gap-2 rounded-md border px-2.5 py-2 text-left", p.manifest.id === selected ? "border-accent bg-accent/10" : "border-line hover:bg-panel-2")}
                >
                  <StatusDot tone={st.tone} />
                  <span className="min-w-0 flex-1">
                    <span className="block truncate text-sm font-medium">{p.manifest.name}</span>
                    <span className="block truncate text-[11px] text-muted">
                      {p.manifest.version} · {st.text}
                    </span>
                  </span>
                </button>
              );
            })}
          </nav>
          {data.examples.length > 0 && (
            <section className="rounded-md border border-line p-3" aria-label="Example plugins">
              <h3 className="mb-2 flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide text-muted">
                <Package size={13} /> Examples
              </h3>
              <ul className="space-y-2">
                {data.examples.map((e) => (
                  <li key={e.folder} className="flex items-start justify-between gap-2">
                    <span className="min-w-0">
                      <span className="block text-sm font-medium">{e.name}</span>
                      <span className="line-clamp-2 block text-[11px] text-muted">{e.description}</span>
                    </span>
                    <Button size="sm" variant="secondary" aria-label={`${e.installed ? "Reinstall" : "Install"} ${e.name}`} onClick={() => inspect({ example: e.folder })}>
                      {e.installed ? "Reinstall" : "Install"}
                    </Button>
                  </li>
                ))}
              </ul>
            </section>
          )}
        </div>
        <div className="min-w-0">
          {current ? (
            <PluginDetail key={current.manifest.id} plugin={current} data={data} setData={setData} onUninstall={() => setConfirm(current)} />
          ) : (
            <div className="max-w-prose space-y-2 text-sm text-muted">
              <p>Plugins can react to chat and alerts, add steps and triggers to Automation, and add widgets to your overlays.</p>
              <p>Each one asks for specific permissions when you install it; it can't do anything else. Writing your own? See docs/PLUGINS.md.</p>
            </div>
          )}
        </div>
      </div>

      {inspection && (
        <InstallDialog
          inspection={inspection}
          data={data}
          onClose={() => setInspection(null)}
          onInstalled={(d, id) => {
            setData(d);
            setSelected(id);
            setInspection(null);
          }}
        />
      )}
      <Dialog
        open={!!confirm}
        title={`Uninstall ${confirm?.manifest.name}?`}
        onClose={() => setConfirm(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirm(null)}>
              Cancel
            </Button>
            <Button
              variant="danger"
              onClick={() =>
                confirm &&
                backend.uninstallPlugin(confirm.manifest.id).then(
                  (d) => {
                    setData(d);
                    setSelected(null);
                    setConfirm(null);
                  },
                  (e) => setError(toBackendError(e).message),
                )
              }
            >
              Uninstall
            </Button>
          </>
        }
      >
        <p className="text-sm">Its files, settings, saved data and secrets are removed. Workflows that use it stay, but their plugin steps will fail until it's installed again.</p>
      </Dialog>
    </div>
  );
}
