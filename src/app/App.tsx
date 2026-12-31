import { lazy, Suspense } from "react";
import { StartupNotices } from "../components/shell/StartupNotices";
import { Sidebar } from "../components/shell/Sidebar";
import { TopBar } from "../components/shell/TopBar";
import { Button, KeyValue, Notice, Spinner, cx } from "../components/ui";
import { Onboarding } from "../features/onboarding/Onboarding";
import { LiveProvider } from "../features/live/LiveContext";
import { RecordingProvider } from "../features/recordings/useRecording";
import { OverviewPage } from "../features/overview/OverviewPage";
import { PairingDialog } from "../features/integrations/PairingDialog";
import { useApp } from "./AppContext";
import type { SectionId } from "./sections";

// Heavier sections load on first visit to keep startup lean.
const StudioPage = lazy(() => import("../features/studio/StudioPage").then((m) => ({ default: m.StudioPage })));
const SettingsPage = lazy(() => import("../features/settings/SettingsPage").then((m) => ({ default: m.SettingsPage })));
const AudioPage = lazy(() => import("../features/audio/AudioPage").then((m) => ({ default: m.AudioPage })));
const RecordingsPage = lazy(() => import("../features/recordings/RecordingsPage").then((m) => ({ default: m.RecordingsPage })));
const DestinationsPage = lazy(() => import("../features/live/DestinationsPage").then((m) => ({ default: m.DestinationsPage })));
const AnalyticsPage = lazy(() => import("../features/live/AnalyticsPage").then((m) => ({ default: m.AnalyticsPage })));
const BotPage = lazy(() => import("../features/bot/BotPage").then((m) => ({ default: m.BotPage })));
const OverlaysPage = lazy(() => import("../features/overlays/OverlaysPage").then((m) => ({ default: m.OverlaysPage })));
const AutomationPage = lazy(() => import("../features/automation/AutomationPage").then((m) => ({ default: m.AutomationPage })));
const IntegrationsPage = lazy(() => import("../features/integrations/IntegrationsPage").then((m) => ({ default: m.IntegrationsPage })));
const PluginsPage = lazy(() => import("../features/plugins/PluginsPage").then((m) => ({ default: m.PluginsPage })));
const PlannedPage = lazy(() => import("../features/planned/PlannedPage").then((m) => ({ default: m.PlannedPage })));

function SectionView({ id }: { id: SectionId }) {
  switch (id) {
    case "overview":
      return <OverviewPage />;
    case "studio":
      return <StudioPage />;
    case "settings":
      return <SettingsPage />;
    case "audio":
      return <AudioPage />;
    case "recordings":
      return <RecordingsPage />;
    case "destinations":
      return <DestinationsPage />;
    case "analytics":
      return <AnalyticsPage />;
    case "bot":
      return <BotPage />;
    case "overlays":
      return <OverlaysPage />;
    case "automation":
      return <AutomationPage />;
    case "integrations":
      return <IntegrationsPage />;
    case "plugins":
      return <PluginsPage />;
    default:
      return <PlannedPage id={id} />;
  }
}

function FullScreenMessage({ children }: { children: React.ReactNode }) {
  return <div className="flex h-full items-center justify-center p-8">{children}</div>;
}

export function App() {
  const { state, section, reload } = useApp();

  if (state.status === "loading") {
    return <FullScreenMessage><Spinner label="Starting Rogue Studio…" /></FullScreenMessage>;
  }

  if (state.status === "unreachable" || state.status === "startupError") {
    return (
      <FullScreenMessage>
        <div className="w-full max-w-lg space-y-4">
          <Notice tone="danger" title={state.status === "startupError" ? "Rogue Studio could not open its settings" : "Rogue Studio's backend is not reachable"}>
            {state.error?.message}
          </Notice>
          {state.app && (
            <div className="rounded-md border border-line bg-panel p-4">
              <KeyValue rows={[["Database", <code className="font-mono text-xs">{state.app.paths.database}</code>], ["Error code", state.error?.code]]} />
              <p className="mt-3 text-xs text-muted">
                Your data has not been changed. If this database came from a newer Rogue Studio, update the app. Otherwise move the
                file aside and restart to begin with fresh settings.
              </p>
            </div>
          )}
          <Button onClick={() => void reload()}>Try again</Button>
        </div>
      </FullScreenMessage>
    );
  }

  if (!state.settings?.onboardingCompleted) return <Onboarding />;

  return (
    <LiveProvider>
    <RecordingProvider>
    <div className="flex h-full">
      <Sidebar />
      <div className="flex min-w-0 flex-1 flex-col">
        <TopBar />
        <StartupNotices />
        <main className={cx("min-h-0 flex-1 overflow-y-auto", section === "studio" ? "p-3" : "p-6")}>
          <Suspense fallback={<Spinner label="Loading…" />}>
            <SectionView id={section} />
          </Suspense>
        </main>
      </div>
      <PairingDialog />
    </div>
    </RecordingProvider>
    </LiveProvider>
  );
}
