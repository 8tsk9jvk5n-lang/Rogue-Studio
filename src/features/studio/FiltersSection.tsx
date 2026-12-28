import { Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, Select, TextInput } from "../../components/ui";
import type { FilterSpec, SceneItem } from "../../lib/types";

type Kind = FilterSpec["kind"];

const META: Record<Kind, { label: string; audio: boolean; make: () => FilterSpec; fields: [string, string, number?][] }> = {
  noiseSuppression: { label: "Noise suppression", audio: true, make: () => ({ kind: "noiseSuppression" }), fields: [] },
  noiseGate: { label: "Noise gate", audio: true, make: () => ({ kind: "noiseGate", openDb: -26, closeDb: -32 }), fields: [["openDb", "Open at (dB)"], ["closeDb", "Close at (dB)"]] },
  compressor: { label: "Compressor", audio: true, make: () => ({ kind: "compressor", ratio: 4, thresholdDb: -18 }), fields: [["ratio", "Ratio (:1)", 0.5], ["thresholdDb", "Threshold (dB)"]] },
  limiter: { label: "Limiter", audio: true, make: () => ({ kind: "limiter", thresholdDb: -6 }), fields: [["thresholdDb", "Threshold (dB)"]] },
  gain: { label: "Gain", audio: true, make: () => ({ kind: "gain", db: 0 }), fields: [["db", "Gain (dB)", 0.5]] },
  equalizer: { label: "Equaliser", audio: true, make: () => ({ kind: "equalizer", lowDb: 0, midDb: 0, highDb: 0 }), fields: [["lowDb", "Low (dB)"], ["midDb", "Mid (dB)"], ["highDb", "High (dB)"]] },
  chromaKey: { label: "Chroma key", audio: false, make: () => ({ kind: "chromaKey", color: 0x00ff00, similarity: 400, smoothness: 80 }), fields: [["similarity", "Similarity (1–1000)"], ["smoothness", "Smoothness (1–1000)"]] },
  colorCorrection: {
    label: "Colour correction",
    audio: false,
    make: () => ({ kind: "colorCorrection", brightness: 0, contrast: 0, saturation: 0, gamma: 0, opacity: 1 }),
    fields: [["brightness", "Brightness", 0.05], ["contrast", "Contrast", 0.05], ["saturation", "Saturation", 0.05], ["gamma", "Gamma", 0.05], ["opacity", "Opacity (0–1)", 0.05]],
  },
};

const hex = (n: number) => `#${n.toString(16).padStart(6, "0")}`;

export function FiltersSection({ item, onSave }: { item: SceneItem; onSave: (filters: FilterSpec[]) => Promise<boolean> }) {
  const [draft, setDraft] = useState<FilterSpec[]>(item.filters);
  useEffect(() => setDraft(item.filters), [item.filters]);
  const isAudioOnly = item.source.kind === "microphone" || item.source.kind === "desktopAudio";
  const hasAudio = isAudioOnly || item.source.kind === "mediaFile";
  const available = (Object.keys(META) as Kind[]).filter((k) => (META[k].audio ? hasAudio : !isAudioOnly));
  const dirty = JSON.stringify(draft) !== JSON.stringify(item.filters);
  const update = (i: number, patch: Record<string, number>) => setDraft(draft.map((f, j) => (j === i ? ({ ...f, ...patch } as FilterSpec) : f)));

  return (
    <div className="space-y-2 border-t border-line pt-3">
      <div className="flex items-center justify-between">
        <p className="text-xs font-medium">Filters</p>
        <Select
          aria-label="Add filter"
          className="h-7 w-44 text-xs"
          value=""
          disabled={item.locked}
          onChange={(e) => {
            if (!e.target.value) return;
            const next = [...draft, META[e.target.value as Kind].make()];
            setDraft(next);
            void onSave(next);
          }}
          options={[{ value: "", label: "Add filter…" }, ...available.map((k) => ({ value: k, label: META[k].label }))]}
        />
      </div>
      {draft.length === 0 && <p className="text-xs text-muted">No filters.</p>}
      <ul aria-label="Filters" className="space-y-2">
        {draft.map((f, i) => (
          <li key={i} className="rounded-md border border-line p-2">
            <div className="flex items-center justify-between">
              <span className="text-xs font-medium">{META[f.kind].label}</span>
              <Button
                size="sm"
                variant="ghost"
                aria-label={`Remove ${META[f.kind].label}`}
                disabled={item.locked}
                onClick={() => {
                  const next = draft.filter((_, j) => j !== i);
                  setDraft(next);
                  void onSave(next);
                }}
              >
                <Trash2 className="size-3.5" />
              </Button>
            </div>
            {(META[f.kind].fields.length > 0 || f.kind === "chromaKey") && (
              <div className="mt-1 grid grid-cols-2 gap-2">
                {f.kind === "chromaKey" && (
                  <label className="flex flex-col gap-1 text-[11px] text-muted">
                    Key colour
                    <input type="color" aria-label="Key colour" value={hex(f.color)} onChange={(e) => update(i, { color: parseInt(e.target.value.slice(1), 16) })} className="h-8 w-full rounded border border-line-strong bg-bg" />
                  </label>
                )}
                {META[f.kind].fields.map(([key, label, step]) => (
                  <label key={key} className="flex flex-col gap-1 text-[11px] text-muted">
                    {label}
                    <TextInput
                      type="number"
                      aria-label={`${META[f.kind].label} ${label}`}
                      step={step ?? 1}
                      className="h-8 font-mono text-xs"
                      value={(f as unknown as Record<string, number>)[key]}
                      onChange={(e) => update(i, { [key]: Number(e.target.value) })}
                    />
                  </label>
                ))}
              </div>
            )}
          </li>
        ))}
      </ul>
      {dirty && (
        <div className="flex justify-end gap-2">
          <Button size="sm" variant="ghost" onClick={() => setDraft(item.filters)}>Revert</Button>
          <Button size="sm" variant="primary" disabled={item.locked} onClick={() => onSave(draft)}>Apply filters</Button>
        </div>
      )}
    </div>
  );
}
