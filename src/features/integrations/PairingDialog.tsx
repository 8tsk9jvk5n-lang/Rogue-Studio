import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog } from "../../components/ui";
import type { StreamDeckOverview } from "../../lib/types";

/** Asks once whether a Stream Deck may control Rogue Studio, on any page. */
export function PairingDialog() {
  const { backend } = useReadyApp();
  const [ask, setAsk] = useState<StreamDeckOverview["pairing"]>(null);
  useEffect(() => {
    const load = () => void backend.getStreamDeck().then((d) => setAsk(d.pairing), () => {});
    load();
    return backend.onStreamDeckChanged(load);
  }, [backend]);
  const answer = (allow: boolean) => {
    if (!ask) return;
    void backend.answerPairing(ask.id, allow).then((d) => setAsk(d.pairing), () => setAsk(null));
  };
  return (
    <Dialog
      open={!!ask}
      title="Let a Stream Deck control Rogue Studio?"
      onClose={() => answer(false)}
      footer={
        <>
          <Button variant="ghost" onClick={() => answer(false)}>
            Don't allow
          </Button>
          <Button variant="primary" onClick={() => answer(true)}>
            Allow
          </Button>
        </>
      }
    >
      <p>
        Your Stream Deck's Rogue Studio keys should show <strong className="font-mono text-base text-fg">{ask?.code}</strong>.
      </p>
      <p>Allow it only if the numbers match. It can then go live, record, switch scenes, mute, run workflows and change variables. You can remove it under Integrations.</p>
    </Dialog>
  );
}
