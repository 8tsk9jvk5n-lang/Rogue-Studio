import { Circle, MonitorPlay, Radio, Settings, Square, Type } from "lucide-react";
import { useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button } from "../../components/ui";
import { EndStreamDialog, useGoLive } from "../live/goLive";
import { StreamInfoDialog } from "../live/StreamInfoDialog";
import { useRecording } from "../recordings/useRecording";
import { requestSettingsTab } from "../settings/settingsTab";
import { Dock } from "./Dock";

/** The big buttons at the right, as in OBS. */
export function ControlsDock({ studio, onStudio }: { studio: boolean; onStudio: (on: boolean) => void }) {
  const { navigate } = useReadyApp();
  const { live, onAir, blocked, noPlace } = useGoLive();
  const rec = useRecording();
  const [ending, setEnding] = useState(false);
  const [info, setInfo] = useState(false);
  const wide = "w-full justify-start [&>svg]:shrink-0";
  const settings = (tab: string) => {
    requestSettingsTab(tab);
    navigate("settings");
  };
  return (
    <Dock title="Controls">
      <div className="space-y-1.5 p-0.5">
        {onAir ? (
          <Button size="sm" variant="danger" className={wide} icon={<Square className="size-3.5" />} onClick={() => setEnding(true)}>Stop streaming</Button>
        ) : noPlace ? (
          <Button size="sm" variant="primary" className={wide} title={blocked ?? undefined} icon={<Radio className="size-3.5" />} onClick={() => navigate("destinations")}>Set up streaming</Button>
        ) : (
          <Button size="sm" variant="primary" className={wide} disabled={!!blocked || live.busy} title={blocked ?? undefined} icon={<Radio className="size-3.5" />} onClick={() => void live.goLive()}>
            {live.busy ? "Connecting…" : "Start streaming"}
          </Button>
        )}
        <Button size="sm" className={wide} disabled={!rec.ready || rec.busy} icon={rec.recording ? <Square className="size-3.5 text-danger" /> : <Circle className="size-3.5 text-danger" />} onClick={rec.recording ? rec.stop : rec.start}>
          {rec.recording ? "Finish recording" : "Start recording"}
        </Button>
        <Button size="sm" className={wide} icon={<Type className="size-3.5" />} onClick={() => setInfo(true)}>Title & category</Button>
        <Button size="sm" className={wide} role="switch" aria-checked={studio} aria-label="Studio mode" title="Prepare the next scene off air, then bring it on." icon={<MonitorPlay className={studio ? "size-3.5 text-accent-bright" : "size-3.5"} />} onClick={() => onStudio(!studio)}>
          Studio mode{studio && ": on"}
        </Button>
        <Button size="sm" className={wide} icon={<Settings className="size-3.5" />} onClick={() => settings("video")}>Resolution & video</Button>
      </div>
      <StreamInfoDialog open={info} onClose={() => setInfo(false)} />
      <EndStreamDialog open={ending} onClose={() => setEnding(false)} />
    </Dock>
  );
}
