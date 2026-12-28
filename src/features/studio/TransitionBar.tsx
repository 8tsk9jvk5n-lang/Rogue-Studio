import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Select, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { TransitionKind, TransitionSpec } from "../../lib/types";

const KINDS: { value: TransitionKind; label: string }[] = [
  { value: "cut", label: "Cut" },
  { value: "fade", label: "Fade" },
  { value: "swipe", label: "Swipe" },
  { value: "slide", label: "Slide" },
  { value: "fadeToColor", label: "Fade to black" },
  { value: "stinger", label: "Stinger (video)" },
];

export function TransitionBar({ studio, onStudio }: { studio: boolean; onStudio: (on: boolean) => void }) {
  const { settings, updateSettings } = useReadyApp();
  const [draft, setDraft] = useState<TransitionSpec>(settings.transition);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => setDraft(settings.transition), [settings.transition]);

  const save = (t: TransitionSpec) => {
    setError(null);
    updateSettings({ transition: t }).catch((e) => {
      setError(toBackendError(e).message);
      setDraft(settings.transition);
    });
  };

  return (
    <div className="flex flex-wrap items-end gap-3 rounded-lg border border-line bg-panel px-4 py-3">
      <label className="flex flex-col gap-1 text-xs text-muted">
        Transition
        <Select aria-label="Transition" className="h-8 w-40 text-xs" value={draft.kind} options={KINDS}
          onChange={(e) => {
            const t = { ...draft, kind: e.target.value as TransitionKind };
            setDraft(t);
            if (t.kind !== "stinger" || t.stingerPath) save(t);
          }} />
      </label>
      {draft.kind !== "cut" && draft.kind !== "stinger" && (
        <label className="flex flex-col gap-1 text-xs text-muted">
          Duration (ms)
          <TextInput aria-label="Transition duration" type="number" min={50} max={10000} step={50} className="h-8 w-28 font-mono text-xs" value={draft.durationMs}
            onChange={(e) => setDraft({ ...draft, durationMs: Number(e.target.value) })} onBlur={() => save(draft)} />
        </label>
      )}
      {draft.kind === "stinger" && (
        <>
          <label className="flex min-w-64 flex-1 flex-col gap-1 text-xs text-muted">
            Stinger video
            <TextInput aria-label="Stinger video path" className="h-8 text-xs" placeholder="Full path to a video with transparency (WebM/MOV)" value={draft.stingerPath ?? ""}
              onChange={(e) => setDraft({ ...draft, stingerPath: e.target.value || null })} onBlur={() => draft.stingerPath && save(draft)} />
          </label>
          <label className="flex flex-col gap-1 text-xs text-muted">
            Switch at (ms)
            <TextInput aria-label="Stinger switch point" type="number" min={0} step={50} className="h-8 w-28 font-mono text-xs" value={draft.stingerPointMs}
              onChange={(e) => setDraft({ ...draft, stingerPointMs: Number(e.target.value) })} onBlur={() => draft.stingerPath && save(draft)} />
          </label>
        </>
      )}
      <div className="ml-auto w-64">
        <Toggle label="Studio mode" description="Prepare the next scene off air, then transition to it." checked={studio} onChange={onStudio} />
      </div>
      {error && <p role="alert" className="w-full text-xs text-danger">{error}</p>}
    </div>
  );
}
