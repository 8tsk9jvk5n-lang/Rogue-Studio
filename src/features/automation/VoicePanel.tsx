import { Download, Mic, RefreshCw, Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Field, Notice, Segmented, Select, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { ListenMode, Microphone, VoiceOverview, VoiceSettings, Workflow } from "../../lib/types";
import { keepSame, whileVisible } from "../../lib/visible";

const MODES: { value: ListenMode; label: string }[] = [
  { value: "wakeWord", label: "Wake word" },
  { value: "pushToTalk", label: "Push to talk" },
  { value: "always", label: "Always" },
];

const mb = (bytes: number) => `${Math.round(bytes / 1_000_000)} MB`;

function cx(...c: (string | false | null | undefined)[]) {
  return c.filter(Boolean).join(" ");
}

/** Voice command settings, model download, status and what was heard. */
export function VoicePanel({ workflows }: { workflows: Workflow[] }) {
  const { backend } = useReadyApp();
  const [data, setData] = useState<VoiceOverview | null>(null);
  const [draft, setDraft] = useState<VoiceSettings | null>(null);
  const [mics, setMics] = useState<Microphone[] | null>(null);
  const [micError, setMicError] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [open, setOpen] = useState(false);

  useEffect(() => {
    let alive = true;
    const load = () =>
      backend.getVoice().then(
        (d) => alive && setData((old) => keepSame(old, d)),
        (e) => alive && setError(toBackendError(e).message),
      );
    void load();
    const stop = whileVisible(load, 1000);
    const off = backend.onVoiceHeard(() => void load());
    return () => {
      alive = false;
      stop();
      off();
    };
  }, [backend]);

  useEffect(() => {
    if (data && !draft) setDraft(data.settings);
  }, [data, draft]);

  const loadMics = () => {
    setMicError(null);
    backend.listMicrophones().then(setMics, (e) => setMicError(toBackendError(e).message));
  };
  useEffect(() => {
    if (open && mics === null) loadMics();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  if (!data || !draft) return null;
  const saved = data.settings;
  const dirty = JSON.stringify(draft) !== JSON.stringify(saved);
  const lang = data.languages.find((l) => l.code === draft.language);
  const dl = data.download && data.download.language === draft.language ? data.download : null;
  const downloading = !!dl && !dl.done && !dl.error;
  const st = data.status;
  const tone = st.state === "listening" ? "bg-success" : st.state === "error" ? "bg-danger" : st.state === "off" ? "bg-faint" : "bg-warning";

  async function save(next: VoiceSettings) {
    setError(null);
    try {
      const d = await backend.setVoiceSettings(next);
      setData(d);
      setDraft(d.settings);
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  async function download() {
    if (!lang) return;
    setError(null);
    try {
      await backend.downloadVoiceModel(lang.code);
      setData(await backend.getVoice());
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  const problemText = (workflowId: string) => workflows.find((w) => w.id === workflowId)?.name;

  return (
    <section className="rounded-md border border-line p-3" aria-label="Voice commands">
      <div className="mb-2 flex items-center justify-between gap-2">
        <h3 className="flex items-center gap-1.5 text-xs font-semibold uppercase tracking-wide text-muted">
          <Mic size={13} /> Voice commands
        </h3>
        <Toggle hideLabel label="Voice commands on" checked={saved.enabled} onChange={(enabled) => save({ ...saved, enabled })} />
      </div>

      <div className="flex items-start gap-2 text-sm" role="status" aria-label="Voice status">
        <span className={cx("mt-1.5 h-2 w-2 shrink-0 rounded-full", tone)} aria-hidden />
        <div className="min-w-0 flex-1">
          <p>{st.state === "off" ? "Off" : st.state === "starting" ? "Starting…" : st.message || st.state}</p>
          {st.state === "listening" && (
            <>
              <p className="truncate text-xs text-muted">
                {st.microphone} · {st.phrases} phrase{st.phrases === 1 ? "" : "s"}
                {st.talking && " · listening now"}
              </p>
              <div className="mt-1 h-1 overflow-hidden rounded bg-panel-3" aria-label="Microphone level" role="meter" aria-valuemin={0} aria-valuemax={100} aria-valuenow={Math.round(data.level * 100)}>
                <div className="h-full bg-success" style={{ width: `${Math.min(100, data.level * 400)}%` }} />
              </div>
            </>
          )}
        </div>
      </div>

      {!data.libraryAvailable && (
        <Notice tone="warning" title="Not included in this build" className="mt-2">
          Run <code>npm run fetch-voice</code> (or <code>npm run fetch-obs</code>) before building, so the speech library is bundled.
        </Notice>
      )}
      {error && (
        <Notice tone="danger" title="Voice" className="mt-2">
          {error}
        </Notice>
      )}
      {data.problems.length > 0 && (
        <Notice tone="warning" title="Phrases that can't be heard" className="mt-2">
          <ul className="list-disc pl-4 text-xs">
            {data.problems.map((p) => (
              <li key={p.workflowId + p.phrase}>
                {problemText(p.workflowId) ? `${problemText(p.workflowId)}: ` : ""}
                {p.message}
              </li>
            ))}
          </ul>
        </Notice>
      )}

      {lang && !lang.installed && (
        <div className="mt-3 space-y-1.5">
          <p className="text-xs text-muted">
            Speech is recognised on this computer with the {lang.name} model ({mb(lang.sizeBytes)}, downloaded once from alphacephei.com and checked).
          </p>
          {downloading ? (
            <div className="space-y-1">
              <div className="h-1.5 overflow-hidden rounded bg-panel-3" role="progressbar" aria-label="Model download" aria-valuenow={Math.round((dl!.received / Math.max(1, dl!.total)) * 100)}>
                <div className="h-full bg-accent" style={{ width: `${(dl!.received / Math.max(1, dl!.total)) * 100}%` }} />
              </div>
              <div className="flex items-center justify-between text-xs text-muted">
                <span>
                  {mb(dl!.received)} of {mb(dl!.total)}
                </span>
                <Button size="sm" variant="ghost" onClick={() => backend.cancelVoiceDownload()}>
                  Cancel
                </Button>
              </div>
            </div>
          ) : (
            <Button size="sm" variant="secondary" icon={<Download size={14} />} onClick={download} disabled={!data.libraryAvailable}>
              Download {lang.name} model ({mb(lang.sizeBytes)})
            </Button>
          )}
          {dl?.error && <p className="text-xs text-danger">{dl.error}</p>}
        </div>
      )}

      <button type="button" className="mt-3 text-xs text-accent hover:underline" aria-expanded={open} onClick={() => setOpen(!open)}>
        {open ? "Hide voice settings" : "Voice settings"}
      </button>

      {open && (
        <div className="mt-2 space-y-3">
          <Field label="Language" htmlFor="voice-lang">
            <Select
              id="voice-lang"
              value={draft.language}
              onChange={(e) => {
                const next = data.languages.find((l) => l.code === e.target.value)!;
                const oldDefault = data.languages.find((l) => l.code === draft.language)?.defaultWakeWord;
                setDraft({ ...draft, language: next.code, wakeWord: draft.wakeWord.trim().toLowerCase() === oldDefault ? next.defaultWakeWord : draft.wakeWord });
              }}
              options={data.languages.map((l) => ({ value: l.code, label: `${l.name}${l.installed ? " ✓" : ` (${mb(l.sizeBytes)} download)`}` }))}
            />
          </Field>
          <Segmented label="Listen" value={draft.mode} onChange={(mode) => setDraft({ ...draft, mode })} options={MODES} />
          {draft.mode === "wakeWord" && (
            <Field label="Wake word" htmlFor="voice-wake" hint={`Say it before each command: "${draft.wakeWord.trim() || "…"}, start recording".`}>
              <TextInput id="voice-wake" value={draft.wakeWord} maxLength={40} onChange={(e) => setDraft({ ...draft, wakeWord: e.target.value })} />
            </Field>
          )}
          {draft.mode === "pushToTalk" && (
            <Field label="Push-to-talk key" htmlFor="voice-ptt" hint="Hold it while you speak; works while a game has focus. E.g. F9 or CommandOrControl+Space.">
              <TextInput id="voice-ptt" value={draft.pushToTalk} maxLength={40} onChange={(e) => setDraft({ ...draft, pushToTalk: e.target.value })} />
            </Field>
          )}
          {draft.mode === "always" && <p className="text-xs text-muted">Every phrase works on its own. Phrases need at least two words; people near your microphone could trigger them too.</p>}
          <Field label="Microphone" htmlFor="voice-mic" hint={micError ?? undefined}>
            <div className="flex gap-1.5">
              <Select
                id="voice-mic"
                value={draft.device ?? ""}
                onChange={(e) => setDraft({ ...draft, device: e.target.value || null })}
                options={[
                  { value: "", label: "System default" },
                  ...(mics ?? []).map((m) => ({ value: m.id, label: m.name + (m.isDefault ? " (default)" : "") })),
                  ...(draft.device && mics && !mics.some((m) => m.id === draft.device) ? [{ value: draft.device, label: "Saved microphone (not connected)" }] : []),
                ]}
              />
              <Button size="sm" variant="ghost" icon={<RefreshCw size={14} />} aria-label="Refresh microphones" onClick={loadMics} />
            </div>
          </Field>
          <Field label={`Only act when sure: ${Math.round(draft.minConfidence * 100)}%`} htmlFor="voice-conf" hint="Higher ignores more unclear speech; lower catches more.">
            <input id="voice-conf" type="range" min={30} max={95} step={5} value={Math.round(draft.minConfidence * 100)} onChange={(e) => setDraft({ ...draft, minConfidence: Number(e.target.value) / 100 })} className="w-full" />
          </Field>
          <div className="flex items-center justify-between gap-2">
            {lang?.installed ? (
              <Button size="sm" variant="ghost" icon={<Trash2 size={14} />} onClick={() => backend.deleteVoiceModel(lang.code).then(setData, (e) => setError(toBackendError(e).message))}>
                Delete {lang.name} model
              </Button>
            ) : (
              <span />
            )}
            <Button size="sm" variant="primary" disabled={!dirty} onClick={() => save(draft)}>
              Save voice settings
            </Button>
          </div>
          <p className="text-[11px] text-muted">Recognition runs on this computer. Audio isn't recorded or sent anywhere, and only your command phrases can be recognised.</p>
        </div>
      )}

      {data.heard.length > 0 && (
        <div className="mt-3">
          <div className="mb-1 flex items-center justify-between">
            <h4 className="text-[11px] font-semibold uppercase tracking-wide text-muted">Heard</h4>
            <button type="button" className="text-[11px] text-muted hover:text-fg" onClick={() => backend.clearVoiceLog().then(setData)}>
              Clear
            </button>
          </div>
          <ul className="space-y-1" aria-label="Heard voice commands">
            {data.heard.slice(0, 8).map((h, i) => (
              <li key={h.atMs + ":" + i} className="text-xs">
                <span className="font-mono text-[10px] text-muted">{new Date(h.atMs).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" })}</span> "{h.text}"
                {h.ran.length > 0 ? <span className="text-success"> → {h.ran.join(", ")}</span> : <span className="text-muted"> · {h.note}</span>}
              </li>
            ))}
          </ul>
        </div>
      )}
    </section>
  );
}
