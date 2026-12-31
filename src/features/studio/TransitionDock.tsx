import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Select, TextInput } from "../../components/ui";
import { Dock } from "./Dock";
import { FileField } from "./FileField";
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

/** How one scene changes into the next. */
export function TransitionDock() {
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
    <Dock title="Scene transitions">
      <div className="space-y-3 p-1">
      <label className="flex flex-col gap-1 text-xs text-muted">
        Between scenes
        <Select aria-label="Transition" className="h-8 w-full text-xs" value={draft.kind} options={KINDS}
          onChange={(e) => {
            const t = { ...draft, kind: e.target.value as TransitionKind };
            setDraft(t);
            if (t.kind !== "stinger" || t.stingerPath) save(t);
          }} />
      </label>
      {draft.kind !== "cut" && draft.kind !== "stinger" && (
        <label className="flex flex-col gap-1 text-xs text-muted">
          Duration (ms)
          <TextInput aria-label="Transition duration" type="number" min={50} max={10000} step={50} className="h-8 w-full font-mono text-xs" value={draft.durationMs}
            onChange={(e) => setDraft({ ...draft, durationMs: Number(e.target.value) })} onBlur={() => save(draft)} />
        </label>
      )}
      {draft.kind === "stinger" && (
        <>
          <div>
            <FileField id="tr-stinger" label="Stinger video" kind="media" hint="A video with transparency (WebM or MOV)." value={draft.stingerPath ?? ""}
              onChange={(p) => setDraft((d) => ({ ...d, stingerPath: p || null }))} onPick={(p) => p !== settings.transition.stingerPath && save({ ...draft, stingerPath: p })} />
          </div>
          <label className="flex flex-col gap-1 text-xs text-muted">
            Switch at (ms)
            <TextInput aria-label="Stinger switch point" type="number" min={0} step={50} className="h-8 w-full font-mono text-xs" value={draft.stingerPointMs}
              onChange={(e) => setDraft({ ...draft, stingerPointMs: Number(e.target.value) })} onBlur={() => draft.stingerPath && save(draft)} />
          </label>
        </>
      )}
      {error && <p role="alert" className="w-full text-xs text-danger">{error}</p>}
      </div>
    </Dock>
  );
}
