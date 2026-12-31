// Going live and ending it, for the top bar and the controls in Studio.
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog } from "../../components/ui";
import { whileVisible } from "../../lib/visible";
import { isRunning, useLive } from "./LiveContext";

export function useGoLive() {
  const { engine } = useReadyApp();
  const live = useLive();
  const [now, setNow] = useState(() => Date.now());
  const running = live.status?.destinations.filter((d) => isRunning(d.stats.state)) ?? [];
  const onAir = running.length > 0;
  const enabledCount = live.destinations?.filter((d) => d.enabled).length ?? 0;
  // One place fell away while the others go on: you'd never see that in Studio.
  const lost = onAir ? (live.status?.destinations.filter((d) => d.stats.state === "stopped" && d.stats.error) ?? []) : [];
  const lostText = lost.map((d) => `${d.name}: ${d.stats.state === "stopped" ? d.stats.error : ""}`).join(" · ") || null;
  const problem = live.error ?? lostText ?? (live.failures.length ? live.failures.map(([n, e]) => `${n}: ${e}`).join(" · ") : null);
  const blocked =
    engine.state !== "ready"
      ? "Going live needs the media engine."
      : live.destinations && live.destinations.length === 0
        ? "Add a destination first."
        : enabledCount === 0
          ? "Switch on at least one destination."
          : null;

  useEffect(() => {
    if (!onAir) return;
    setNow(Date.now());
    return whileVisible(() => setNow(Date.now()), 1000);
  }, [onAir]);

  const started = live.status?.sessionStartedAt;
  // Nothing to stream to yet: the buttons bring you there.
  const noPlace = !onAir && engine.state === "ready" && live.destinations !== null && enabledCount === 0;
  return { live, running, lost, onAir, enabledCount, problem, blocked, noPlace, onAirMs: started ? Math.max(0, now - started) : 0 };
}

export function EndStreamDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { live, running } = useGoLive();
  return (
    <Dialog
      open={open}
      title="End the stream?"
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>
            Keep streaming
          </Button>
          <Button
            variant="danger"
            onClick={() => {
              onClose();
              void live.endLive();
            }}
          >
            End stream
          </Button>
        </>
      }
    >
      <p>This stops the stream on {running.map((d) => d.name).join(", ")}. To stop only one, use the Destinations page.</p>
    </Dialog>
  );
}
