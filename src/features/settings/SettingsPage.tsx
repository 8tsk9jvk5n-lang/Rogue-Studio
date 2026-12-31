import { ShieldCheck } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, KeyValue, PageHeader, Segmented, Toggle, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import { osLabel } from "../../lib/format";
import type { UiMode } from "../../lib/types";
import { BackupPanel } from "./BackupPanel";
import { ProfileSettingsPanel } from "./ProfileSettingsPanels";
import { ProfilesPanel } from "./ProfilesPanel";
import { AboutPanel, CrashReportsPanel, UpdatesPanel } from "./ReleasePanels";
import { clearSettingsTab, onSettingsTabRequest, requestedSettingsTab } from "./settingsTab";

const TABS = [
  { id: "general", label: "General" },
  { id: "profiles", label: "Profiles" },
  { id: "video", label: "Video" },
  { id: "recording", label: "Recording" },
  { id: "audio", label: "Audio" },
  { id: "backup", label: "Backup" },
  { id: "updates", label: "Updates" },
  { id: "privacy", label: "Crash reports" },
  { id: "diagnostics", label: "Diagnostics" },
  { id: "about", label: "About" },
] as const;
export type TabId = (typeof TABS)[number]["id"];

function GeneralPanel() {
  const { settings, updateSettings } = useReadyApp();
  const [error, setError] = useState<string | null>(null);
  const run = (fn: () => Promise<unknown>) => {
    setError(null);
    fn().catch((e) => setError(toBackendError(e).message));
  };
  return (
    <Card title="General">
      <div className="space-y-5">
        <div className="flex items-start justify-between gap-6">
          <div>
            <p className="text-sm font-medium">Interface mode</p>
            <p className="mt-0.5 max-w-xl text-xs text-muted">
              Beginner Mode shows recommended settings with explanations. Professional Mode adds colour, scaling, file naming and
              engine details. You can switch at any time; nothing is lost.
            </p>
          </div>
          <Segmented<UiMode>
            label="Interface mode"
            value={settings.uiMode}
            onChange={(v) => run(() => updateSettings({ uiMode: v }))}
            options={[{ value: "beginner", label: "Beginner" }, { value: "professional", label: "Professional" }]}
          />
        </div>
        <Toggle
          label="Reduce motion"
          description="Turns off interface animations."
          checked={settings.reduceMotion}
          onChange={(v) => run(() => updateSettings({ reduceMotion: v }))}
        />
        <div className="flex items-start justify-between gap-6">
          <div>
            <p className="text-sm font-medium">Guided setup</p>
            <p className="mt-0.5 text-xs text-muted">Walk through the first-run setup again.</p>
          </div>
          <Button size="sm" onClick={() => run(() => updateSettings({ onboardingCompleted: false }))}>Run setup again</Button>
        </div>
        {error && <p role="alert" className="text-sm text-danger">{error}</p>}
      </div>
    </Card>
  );
}

function DiagnosticsPanel() {
  const { info, engine, selfTest: report, selfTestRunning: busy, runSelfTest: test } = useReadyApp();
  return (
    <div className="space-y-4">
      <Card title="Application">
        <KeyValue
          rows={[
            ["Version", info.version],
            ["Platform", `${osLabel(info.os)} · ${info.arch}`],
            ["Database schema", info.schemaVersion ?? "unavailable"],
            ["Data folder", <code className="font-mono text-xs">{info.paths.dataDir}</code>],
            ["Database", <code className="font-mono text-xs">{info.paths.database}</code>],
            ["Log file", info.paths.logFile ? <code className="font-mono text-xs">{info.paths.logFile}</code> : "Logging to console only"],
          ]}
        />
        <p className="mt-3 text-xs text-muted">Logs never contain stream keys or tokens; they are removed before anything is written.</p>
      </Card>
      <Card
        title="Secure credential storage"
        actions={<Button size="sm" icon={<ShieldCheck className="size-3.5" />} busy={busy} onClick={test}>Run check</Button>}
      >
        {report ? (
          <div className="flex items-start gap-2 text-sm">
            <Badge tone={report.ok ? "success" : "danger"}>{report.ok ? "Working" : "Failed"}</Badge>
            <span className="text-muted">{report.backend}: {report.detail}</span>
          </div>
        ) : (
          <p className="text-sm text-muted">Writes, reads back and removes a throwaway credential in the OS keychain.</p>
        )}
      </Card>
      <Card title="Media engine">
        <KeyValue
          rows={[
            ["Engine", engine.engineName],
            ["State", <Badge tone={engine.state === "ready" ? "success" : "warning"}>{engine.state}</Badge>],
            ["Details", engine.state === "notInstalled" ? engine.reason : engine.state === "failed" ? engine.message : "—"],
          ]}
        />
      </Card>
    </div>
  );
}

export function SettingsPage() {
  const [tab, setTab] = useState<TabId>(() => {
    const t = requestedSettingsTab();
    return TABS.some((x) => x.id === t) ? (t as TabId) : "general";
  });
  useEffect(() => {
    clearSettingsTab();
    return onSettingsTabRequest((t) => {
      if (TABS.some((x) => x.id === t)) setTab(t as TabId);
    });
  }, []);
  return (
    <div>
      <PageHeader title="Settings" description="Everything here is saved on this computer and is there again when Rogue Studio starts." />
      <div role="tablist" aria-label="Settings sections" className="mb-4 flex gap-1 border-b border-line">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => setTab(t.id)}
            className={cx(
              "-mb-px border-b-2 px-3 py-2 text-sm transition-colors",
              tab === t.id ? "border-accent text-fg" : "border-transparent text-muted hover:text-fg",
            )}
          >
            {t.label}
          </button>
        ))}
      </div>
      <div role="tabpanel" aria-label={TABS.find((t) => t.id === tab)?.label}>
        {tab === "general" && <GeneralPanel />}
        {tab === "profiles" && <ProfilesPanel />}
        {(tab === "video" || tab === "recording" || tab === "audio") && <ProfileSettingsPanel section={tab} />}
        {tab === "backup" && <BackupPanel />}
        {tab === "updates" && <UpdatesPanel />}
        {tab === "privacy" && <CrashReportsPanel />}
        {tab === "diagnostics" && <DiagnosticsPanel />}
        {tab === "about" && <AboutPanel />}
      </div>
    </div>
  );
}
