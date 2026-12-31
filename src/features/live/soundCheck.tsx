// Before going live: is there sound, and does the microphone hear anything?
import { Mic, MicOff } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog } from "../../components/ui";
import type { Backend } from "../../lib/backend";
import type { SceneItem, ScenesState } from "../../lib/types";
import { whileVisible } from "../../lib/visible";
import { keyOf } from "../audio/AddSoundMenu";
import { hasAudio, METER_FLOOR } from "../audio/meters";

export type SoundProblem = { kind: "noSound" | "noMic" | "muted" } | { kind: "silent"; mics: SceneItem[] };

/** Even a quiet room gives a working microphone a little noise; one that's broken or switched off gives nothing at all. */
const NOTHING_DB = -100;
const LISTEN_MS = 1500;
const EVERY_MS = 100;

/** What viewers get: channels of the mixer, and visible sources of the scene. */
function sounding(st: ScenesState): SceneItem[] {
  const inMixer = new Set(st.mixer.map((c) => keyOf(c.source)));
  const scene = st.collection.scenes.find((s) => s.id === st.activeSceneId)?.items ?? [];
  return [...st.mixer, ...scene.filter((i) => i.visible && hasAudio(i) && !inMixer.has(keyOf(i.source)))];
}
const reachesViewers = ({ audio: a }: SceneItem) => !a.muted && a.volumeDb > METER_FLOOR && (a.tracks & 1) !== 0 && a.monitoring !== "monitorOnly";

async function hears(backend: Backend, mics: SceneItem[]): Promise<boolean> {
  const levels = await backend.getAudioLevels();
  return levels.some((l) => mics.some((m) => m.id === l.id) && l.peakDb.some((v) => v != null && v > NOTHING_DB));
}

/** null: all fine. Going live never fails because this couldn't look. */
export async function checkSound(backend: Backend): Promise<SoundProblem | null> {
  try {
    const all = sounding(await backend.getScenes());
    if (!all.length) return { kind: "noSound" };
    const mics = all.filter((i) => i.source.kind === "microphone");
    if (!mics.length) return { kind: "noMic" };
    const on = mics.filter(reachesViewers);
    if (!on.length) return { kind: "muted" };
    for (const until = Date.now() + LISTEN_MS; Date.now() < until; ) {
      if (await hears(backend, on)) return null;
      await new Promise((r) => setTimeout(r, EVERY_MS));
    }
    return { kind: "silent", mics: on };
  } catch {
    return null;
  }
}

// "Don't ask again", for people who stream without a microphone or start muted.
const skipKey = (kind: string) => `sound-check-skip-${kind}`;
export function skipped(kind: string): boolean {
  try {
    return localStorage.getItem(skipKey(kind)) === "1";
  } catch {
    return false;
  }
}
function skip(kind: string) {
  try {
    localStorage.setItem(skipKey(kind), "1");
  } catch {
    // Then it asks again next time.
  }
}

const TEXT: Record<SoundProblem["kind"], { title: string; text: string }> = {
  noSound: { title: "Your stream has no sound", text: "There's nothing in the mixer, so viewers would hear nothing." },
  noMic: { title: "There's no microphone in the mixer", text: "Viewers won't hear you. Does your voice come in through another channel, such as Wave Link? Then this is fine." },
  muted: { title: "Your microphone is off", text: "It's muted, or its volume is all the way down, so viewers won't hear you." },
  silent: { title: "Your microphone hears nothing", text: "Say something. Still nothing? Check the mute button on the microphone, its cable, and that you chose the right one." },
};

export function SoundCheckDialog({ problem, onClose, onGo }: { problem: SoundProblem | null; onClose: () => void; onGo: () => void }) {
  const { backend, navigate } = useReadyApp();
  const [heard, setHeard] = useState(false);
  const [never, setNever] = useState(false);
  useEffect(() => {
    setHeard(false);
    setNever(false);
    if (problem?.kind !== "silent") return;
    const { mics } = problem;
    return whileVisible(() => void hears(backend, mics).then((yes) => yes && setHeard(true), () => {}), EVERY_MS);
  }, [backend, problem]);
  if (!problem) return null;
  const { title, text } = TEXT[problem.kind];
  const canSkip = problem.kind === "noMic" || problem.kind === "muted";
  return (
    <Dialog
      open
      title={heard ? "Your microphone works" : title}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" className="mr-auto" onClick={onClose}>Not yet</Button>
          {!heard && (
            <Button
              variant="primary"
              onClick={() => {
                onClose();
                navigate("audio");
              }}
            >
              Open the mixer
            </Button>
          )}
          <Button
            variant={heard ? "primary" : "secondary"}
            onClick={() => {
              if (never) skip(problem.kind);
              onGo();
            }}
          >
            {heard ? "Go live" : "Go live anyway"}
          </Button>
        </>
      }
    >
      <p role="status" className="flex items-start gap-3 text-sm">
        {heard ? <Mic className="mt-0.5 size-5 shrink-0 text-success" aria-hidden /> : <MicOff className="mt-0.5 size-5 shrink-0 text-warning" aria-hidden />}
        <span>{heard ? "It hears you. You're ready." : text}</span>
      </p>
      {canSkip && (
        <label className="flex cursor-pointer items-center gap-2 text-sm text-muted">
          <input type="checkbox" className="size-4 accent-[var(--color-accent)]" checked={never} onChange={(e) => setNever(e.target.checked)} />
          Don't ask this again
        </label>
      )}
    </Dialog>
  );
}
