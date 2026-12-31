import { Bug, Download, ExternalLink, FolderOpen, RefreshCw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, Dialog, KeyValue, Notice, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import { osLabel } from "../../lib/format";
import type { AboutInfo, CrashOverview, UpdateStatus } from "../../lib/types";

const when = (ms: number) => new Date(ms).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });

export function UpdatesPanel() {
  const { backend, updateSettings } = useReadyApp();
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  const [busy, setBusy] = useState<"check" | "install" | null>(null);
  const [progress, setProgress] = useState<{ received: number; total: number | null } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [checked, setChecked] = useState(false);
  const [site, setSite] = useState<string | null>(null);

  useEffect(() => {
    backend.updateStatus().then(setStatus, (e) => setError(toBackendError(e).message));
    backend.about().then((a) => setSite(a.sourceUrl), () => {});
    const offA = backend.onUpdateAvailable(() => backend.updateStatus().then(setStatus, () => {}));
    const offP = backend.onUpdateProgress(setProgress);
    return () => {
      offA();
      offP();
    };
  }, [backend]);

  if (!status) return null;

  async function check() {
    setBusy("check");
    setError(null);
    try {
      setStatus(await backend.checkForUpdates());
      setChecked(true);
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(null);
    }
  }

  async function install() {
    setBusy("install");
    setError(null);
    try {
      await backend.installUpdate();
    } catch (e) {
      setError(toBackendError(e).message);
      setBusy(null);
    }
  }

  return (
    <Card title="Updates">
      <div className="space-y-4">
        <KeyValue
          rows={[
            ["Installed version", status.currentVersion],
            ["Last checked", status.lastChecked ? when(status.lastChecked) : "Not yet"],
          ]}
        />
        {!status.configured ? (
          <Notice tone="info" title="This version doesn't update itself">
            <p>Download the newest version and install it over this one. Your settings stay.</p>
            {site && (
              <Button className="mt-2" size="sm" icon={<ExternalLink className="size-3.5" />} onClick={() => backend.openExternal(`${site}/releases/latest`).catch((e) => setError(toBackendError(e).message))}>
                Open the download page
              </Button>
            )}
          </Notice>
        ) : (
          <>
            <Toggle
              label="Check for updates when Rogue Studio starts"
              description="Asks the release server for the newest version number. Nothing about you or your streams is sent."
              checked={status.checkAutomatically}
              onChange={(v) =>
                updateSettings({ checkUpdates: v }).then(
                  () => setStatus({ ...status, checkAutomatically: v }),
                  (e) => setError(toBackendError(e).message),
                )
              }
            />
            {status.available ? (
              <div className="space-y-3 rounded-md border border-accent/50 bg-accent/5 p-3" aria-label="Available update">
                <p className="text-sm font-medium">
                  Version {status.available.version} is available <Badge tone="accent">New</Badge>
                </p>
                {status.available.notes && <p className="whitespace-pre-wrap text-sm text-muted">{status.available.notes}</p>}
                {busy === "install" && progress && (
                  <div className="h-1.5 overflow-hidden rounded bg-panel-3" role="progressbar" aria-label="Update download" aria-valuenow={progress.total ? Math.round((progress.received / progress.total) * 100) : undefined}>
                    <div className="h-full bg-accent" style={{ width: progress.total ? `${(progress.received / progress.total) * 100}%` : "30%" }} />
                  </div>
                )}
                <Button variant="primary" icon={<Download size={14} />} busy={busy === "install"} onClick={install}>
                  Install and restart
                </Button>
                <p className="text-xs text-muted">The download is checked against this build's signing key before it's installed. Not possible while you're live or recording.</p>
              </div>
            ) : (
              checked && <p className="text-sm text-success">You have the newest version.</p>
            )}
            <Button icon={<RefreshCw size={14} />} busy={busy === "check"} onClick={check}>
              Check for updates
            </Button>
          </>
        )}
        {error && (
          <p role="alert" className="text-sm text-danger">
            {error}
          </p>
        )}
      </div>
    </Card>
  );
}

export function CrashReportsPanel() {
  const { backend } = useReadyApp();
  const [data, setData] = useState<CrashOverview | null>(null);
  const [open, setOpen] = useState<{ id: string; text: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const run = (f: () => Promise<unknown>) => {
    setError(null);
    f().catch((e) => setError(toBackendError(e).message));
  };
  useEffect(() => {
    backend.crashReports().then(setData, (e) => setError(toBackendError(e).message));
  }, [backend]);
  if (!data) return null;

  async function copy() {
    if (!open) return;
    try {
      await navigator.clipboard.writeText(open.text);
      setCopied(true);
      setTimeout(() => setCopied(false), 1500);
    } catch {
      setError("Couldn't copy; select the text and copy it instead.");
    }
  }

  return (
    <Card
      title="Crash reports"
      actions={
        <Button size="sm" variant="ghost" icon={<FolderOpen size={14} />} onClick={() => run(() => backend.openCrashFolder())}>
          Open folder
        </Button>
      }
    >
      <div className="space-y-3">
        <p className="text-sm text-muted">
          If Rogue Studio stops unexpectedly, a report is saved on this computer. Reports never leave it unless you copy or share one. Stream keys, tokens and your user name are removed first.
        </p>
        {data.reports.length === 0 ? (
          <p className="text-sm">No crash reports.</p>
        ) : (
          <ul className="divide-y divide-line rounded-md border border-line" aria-label="Crash reports">
            {data.reports.map((r) => (
              <li key={r.id} className="flex items-center gap-3 px-3 py-2">
                <Bug size={14} className="shrink-0 text-muted" />
                <div className="min-w-0 flex-1">
                  <p className="truncate text-sm">{r.summary}</p>
                  <p className="text-xs text-muted">
                    {when(r.atMs)} · {r.kind === "panic" ? "error inside Rogue Studio" : "didn't close normally"}
                  </p>
                </div>
                <Button size="sm" variant="secondary" aria-label={`View report from ${when(r.atMs)}`} onClick={() => run(async () => setOpen({ id: r.id, text: await backend.readCrashReport(r.id) }))}>
                  View
                </Button>
                <Button size="sm" variant="ghost" icon={<Trash2 size={14} />} aria-label={`Delete report from ${when(r.atMs)}`} onClick={() => run(async () => setData(await backend.deleteCrashReport(r.id)))} />
              </li>
            ))}
          </ul>
        )}
        {data.reports.length > 1 && (
          <Button size="sm" variant="ghost" onClick={() => run(async () => setData(await backend.deleteCrashReport(null)))}>
            Delete all
          </Button>
        )}
        {error && (
          <p role="alert" className="text-sm text-danger">
            {error}
          </p>
        )}
      </div>
      <Dialog
        open={!!open}
        title="Crash report"
        onClose={() => setOpen(null)}
        footer={
          <>
            {data.canReport && open && (
              <Button variant="secondary" icon={<ExternalLink size={14} />} onClick={() => run(() => backend.reportCrash(open.id))}>
                Report on the website
              </Button>
            )}
            <Button variant="primary" onClick={copy}>
              {copied ? "Copied" : "Copy"}
            </Button>
          </>
        }
      >
        <pre aria-label="Report text" className="max-h-[50vh] overflow-auto whitespace-pre-wrap rounded-md border border-line bg-bg p-3 font-mono text-[11px]">
          {open?.text}
        </pre>
        {data.canReport && <p className="mt-2 text-xs text-muted">"Report on the website" opens a new issue in your browser with this report filled in; nothing is posted until you submit it there.</p>}
      </Dialog>
    </Card>
  );
}

export function AboutPanel() {
  const { backend } = useReadyApp();
  const [info, setInfo] = useState<AboutInfo | null>(null);
  const [doc, setDoc] = useState<{ title: string; text: string } | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    backend.about().then(setInfo, (e) => setError(toBackendError(e).message));
  }, [backend]);
  const show = (which: "licence" | "notices", title: string) =>
    backend.legalText(which).then(
      (text) => setDoc({ title, text }),
      (e) => setError(toBackendError(e).message),
    );
  if (!info) return null;
  return (
    <Card title="About Rogue Studio">
      <div className="space-y-4">
        <div className="flex items-center gap-3">
          <img src="/logo.png" alt="" className="size-12 rounded-lg" onError={(e) => (e.currentTarget.style.display = "none")} />
          <div>
            <p className="text-base font-semibold">Rogue Studio {info.version}</p>
            <p className="text-xs text-muted">Your stream. Your studio. Your rules.</p>
          </div>
        </div>
        <KeyValue
          rows={[
            ["Version", info.version],
            ["System", `${osLabel(info.os)} · ${info.arch}`],
            ["Licence", info.licence],
            ["Source code", info.sourceUrl ?? "Included with this copy (ask whoever gave it to you)"],
          ]}
        />
        <p className="text-xs text-muted">
          Rogue Studio is free software: you may use, study, share and change it under the GPL. It's built on libobs (OBS Studio), Tauri, Vosk, QuickJS and many other open-source projects.
        </p>
        <div className="flex flex-wrap gap-2">
          <Button size="sm" onClick={() => show("licence", "Licence")}>
            Licence
          </Button>
          <Button size="sm" onClick={() => show("notices", "Third-party notices")}>
            Third-party notices
          </Button>
        </div>
        {error && (
          <p role="alert" className="text-sm text-danger">
            {error}
          </p>
        )}
      </div>
      <Dialog open={!!doc} title={doc?.title ?? ""} onClose={() => setDoc(null)}>
        <pre aria-label={doc?.title} className="max-h-[60vh] overflow-auto whitespace-pre-wrap rounded-md border border-line bg-bg p-3 font-mono text-[11px]">
          {doc?.text}
        </pre>
      </Dialog>
    </Card>
  );
}
