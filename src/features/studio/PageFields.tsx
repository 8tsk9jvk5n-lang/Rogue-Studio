import { useEffect, useState } from "react";
import { Button, Field, TextInput, Toggle } from "../../components/ui";
import type { SourceSpec } from "../../lib/types";

export type PageSource = Extract<SourceSpec, { kind: "browser" }>;
export const NEW_PAGE: PageSource = { kind: "browser", url: "", css: "", width: 800, height: 600, closeWhenHidden: false };

/** As people paste it: with spaces around it, or without https://. */
export function pageAddress(typed: string): string {
  const t = typed.trim();
  return !t || /^[a-z][a-z0-9+.-]*:/i.test(t) ? t : `https://${t}`;
}
/** "https://streamelements.com/…" → "streamelements.com". */
export function pageName(url: string): string {
  try {
    return new URL(url).hostname.replace(/^www\./, "").slice(0, 64);
  } catch {
    return "";
  }
}

/** Address, size and style of a web page. With `onSave` (a source that's there already) there's a button; else every change goes out. */
export function PageFields({ value, disabled, onChange, onSave }: { value: PageSource; disabled?: boolean; onChange?: (p: PageSource) => void; onSave?: (p: PageSource) => void }) {
  const [draft, setDraft] = useState(value);
  const same = JSON.stringify(value);
  useEffect(() => setDraft(JSON.parse(same)), [same]);
  const change = (patch: Partial<PageSource>) => {
    const next = { ...draft, ...patch };
    setDraft(next);
    onChange?.(next);
  };
  const clean = { ...draft, url: pageAddress(draft.url) };
  const number = (id: string, label: string, key: "width" | "height") => (
    <Field label={label} htmlFor={id}>
      <TextInput id={id} type="number" min={16} max={7680} disabled={disabled} value={draft[key] || ""} onChange={(e) => change({ [key]: Math.round(Number(e.target.value)) || 0 })} />
    </Field>
  );
  return (
    <>
      <Field label="Address of the page" htmlFor="page-url" hint="Paste the browser source link of StreamElements, Streamlabs or another service. Keep that link to yourself: who has it can see your alerts.">
        <TextInput id="page-url" value={draft.url} maxLength={4000} disabled={disabled} placeholder="https://" spellCheck={false} autoComplete="off" onChange={(e) => change({ url: e.target.value })} />
      </Field>
      <div className="grid grid-cols-2 gap-2">
        {number("page-width", "Width", "width")}
        {number("page-height", "Height", "height")}
      </div>
      <Toggle label="Close the page while it's hidden" description="It starts again when you show it." checked={draft.closeWhenHidden} disabled={disabled} onChange={(closeWhenHidden) => change({ closeWhenHidden })} />
      <details>
        <summary className="cursor-pointer text-sm text-muted hover:text-fg">Own style (CSS)</summary>
        <textarea aria-label="Own style (CSS)" rows={4} maxLength={20000} disabled={disabled} spellCheck={false} value={draft.css} onChange={(e) => change({ css: e.target.value })} className="mt-2 w-full rounded-md border border-line-strong bg-bg p-2 font-mono text-xs" />
      </details>
      {onSave && (
        <div className="flex justify-end">
          <Button size="sm" variant="primary" disabled={disabled || JSON.stringify(clean) === same} onClick={() => onSave(clean)}>Apply</Button>
        </div>
      )}
    </>
  );
}
