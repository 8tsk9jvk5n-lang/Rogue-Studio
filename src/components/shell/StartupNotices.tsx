import { Bug, Download, X } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { requestSettingsTab } from "../../features/settings/settingsTab";
import type { CrashSummary, UpdateAvailable } from "../../lib/types";

/** One-time notices under the top bar: last session ended badly, or an update is ready. */
export function StartupNotices() {
  const { backend, navigate } = useReadyApp();
  const [crash, setCrash] = useState<CrashSummary | null>(null);
  const [update, setUpdate] = useState<UpdateAvailable | null>(null);
  useEffect(() => {
    backend.crashReports().then(
      (c) => setCrash(c.notice),
      () => {},
    );
    return backend.onUpdateAvailable(setUpdate);
  }, [backend]);

  const go = (tab: "privacy" | "updates") => {
    requestSettingsTab(tab);
    navigate("settings");
  };
  const dismissCrash = () => {
    setCrash(null);
    void backend.dismissCrashNotice().catch(() => {});
  };

  if (!crash && !update) return null;
  return (
    <div className="space-y-px">
      {crash && (
        <div role="status" aria-label="Crash notice" className="flex items-center gap-3 border-b border-warning/40 bg-warning/10 px-6 py-2 text-sm">
          <Bug size={15} className="shrink-0 text-warning" />
          <span className="min-w-0 flex-1">
            {crash.kind === "panic" ? "Rogue Studio stopped unexpectedly last time." : "Rogue Studio didn't close normally last time."} A report was saved on this computer; nothing was sent.
          </span>
          <button
            type="button"
            className="shrink-0 text-accent hover:underline"
            onClick={() => {
              dismissCrash();
              go("privacy");
            }}
          >
            View report
          </button>
          <button type="button" aria-label="Dismiss" className="shrink-0 text-muted hover:text-fg" onClick={dismissCrash}>
            <X size={15} />
          </button>
        </div>
      )}
      {update && (
        <div role="status" aria-label="Update notice" className="flex items-center gap-3 border-b border-accent/40 bg-accent/10 px-6 py-2 text-sm">
          <Download size={15} className="shrink-0 text-accent" />
          <span className="min-w-0 flex-1">Rogue Studio {update.version} is available.</span>
          <button
            type="button"
            className="shrink-0 text-accent hover:underline"
            onClick={() => {
              setUpdate(null);
              go("updates");
            }}
          >
            See what's new
          </button>
          <button type="button" aria-label="Later" className="shrink-0 text-muted hover:text-fg" onClick={() => setUpdate(null)}>
            <X size={15} />
          </button>
        </div>
      )}
    </div>
  );
}
