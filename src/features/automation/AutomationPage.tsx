import { Plus, Trash2, Workflow as WorkflowIcon } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Dialog, Field, Notice, PageHeader, Spinner, TextInput, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { AutomationOverview, RunRecord, Workflow } from "../../lib/types";
import { TEMPLATES, templateInput, type TemplateId } from "./model";
import { VoicePanel } from "./VoicePanel";
import { WorkflowEditor, type Refs } from "./WorkflowEditor";
import { keepSame, whileVisible } from "../../lib/visible";

function time(ms: number) {
  return new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

function RunLog({ runs, filtered }: { runs: RunRecord[]; filtered: boolean }) {
  if (runs.length === 0) return <p className="text-xs text-muted">{filtered ? "This workflow hasn't run yet." : "Nothing has run yet."}</p>;
  return (
    <ol className="space-y-1.5" aria-label="Automation runs">
      {runs.slice(0, 50).map((r) => (
        <li key={r.seq} className="rounded border border-line px-2 py-1.5 text-xs">
          <div className="flex flex-wrap items-center gap-2">
            <span className="font-mono text-[11px] text-muted">{time(r.at)}</span>
            <span className="font-medium">{r.workflowName}</span>
            <span className="text-muted">· {r.trigger}</span>
            <span className="ml-auto">
              {r.outcome.kind === "done" && <Badge tone="success">Done</Badge>}
              {r.outcome.kind === "running" && <Badge tone="accent">Running</Badge>}
              {r.outcome.kind === "failed" && <Badge tone="danger">Failed</Badge>}
              {r.outcome.kind === "skipped" && <Badge>Skipped</Badge>}
            </span>
          </div>
          {r.outcome.kind === "failed" && <p className="mt-1 text-danger">{r.outcome.error}</p>}
          {r.outcome.kind === "skipped" && <p className="mt-1 text-muted">Not run: {r.outcome.reason}.</p>}
          {r.steps.length > 0 && (
            <ul className="mt-1 space-y-0.5 pl-3">
              {r.steps.map((s, i) => (
                <li key={i} className={s.ok ? "text-muted" : "text-danger"}>
                  {s.ok ? "✓" : "✗"} {s.action}
                  {s.detail && ` — ${s.detail}`}
                </li>
              ))}
            </ul>
          )}
        </li>
      ))}
    </ol>
  );
}

function RunLogSection({ data, setData, runs }: { data: AutomationOverview; setData: (d: AutomationOverview) => void; runs: RunRecord[] }) {
  const { backend } = useReadyApp();
  const [asking, setAsking] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const clear = () =>
    backend
      .clearAutomationRuns()
      .then((d) => {
        setData(d);
        setAsking(false);
        setError(null);
      })
      .catch((e) => setError(toBackendError(e).message));
  return (
    <section className="rounded-md border border-line p-3">
      <div className="mb-2 flex items-center justify-between gap-2">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-muted">Recent runs</h3>
        {data.runs.length > 0 &&
          (asking ? (
            <span className="flex items-center gap-1 text-xs">
              Clear all runs?
              <Button size="sm" variant="danger" onClick={clear}>
                Clear
              </Button>
              <Button size="sm" variant="ghost" onClick={() => setAsking(false)}>
                Keep
              </Button>
            </span>
          ) : (
            <Button size="sm" variant="ghost" onClick={() => setAsking(true)}>
              Clear log
            </Button>
          ))}
      </div>
      {error && <p className="mb-2 text-xs text-danger">{error}</p>}
      <RunLog runs={runs} filtered={runs.length !== data.runs.length} />
      <p className="mt-2 text-[11px] text-muted">The last 200 runs are kept on this computer.</p>
    </section>
  );
}

function Variables({ data, setData }: { data: AutomationOverview; setData: (d: AutomationOverview) => void }) {
  const { backend } = useReadyApp();
  const [name, setName] = useState("");
  const [value, setValue] = useState("");
  const [error, setError] = useState<string | null>(null);
  const run = (p: Promise<AutomationOverview>) =>
    p.then((d) => {
      setData(d);
      setError(null);
    }).catch((e) => setError(toBackendError(e).message));
  return (
    <section className="rounded-md border border-line p-3">
      <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">Variables</h3>
      <p className="mb-2 text-xs text-muted">Values your workflows remember, like a death counter. Use them in messages as {"{var.name}"}.</p>
      {data.vars.length > 0 && (
        <ul className="mb-2 space-y-1" aria-label="Variables">
          {data.vars.map(([k, v]) => (
            <li key={k} className="flex items-center gap-2 text-xs">
              <code className="flex-1 truncate">
                {k} = {v}
              </code>
              <Button size="sm" variant="ghost" icon={<Trash2 size={12} />} aria-label={`Delete variable ${k}`} onClick={() => run(backend.deleteAutomationVar(k))} />
            </li>
          ))}
        </ul>
      )}
      <div className="grid grid-cols-[1fr_1fr_auto] items-end gap-2">
        <Field label="Name" htmlFor="var-name">
          <TextInput id="var-name" value={name} maxLength={40} onChange={(e) => setName(e.target.value)} />
        </Field>
        <Field label="Value" htmlFor="var-value">
          <TextInput id="var-value" value={value} maxLength={200} onChange={(e) => setValue(e.target.value)} />
        </Field>
        <Button
          size="sm"
          disabled={!name.trim()}
          onClick={() =>
            run(backend.setAutomationVar(name.trim(), value)).then(() => {
              setName("");
              setValue("");
            })
          }
        >
          Set
        </Button>
      </div>
      {error && <p role="alert" className="mt-1 text-xs text-danger">{error}</p>}
    </section>
  );
}

export function AutomationPage() {
  const { backend } = useReadyApp();
  const [data, setData] = useState<AutomationOverview | null>(null);
  const [refs, setRefs] = useState<Refs>({ scenes: [], mixer: [], overlays: [], plugins: [] });
  const [selected, setSelected] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [template, setTemplate] = useState<TemplateId>("raid");
  const [createError, setCreateError] = useState<string | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<Workflow | null>(null);

  const loadRefs = useCallback(async () => {
    const [scenes, summaries, plugins] = await Promise.all([backend.getScenes().catch(() => null), backend.listOverlays().catch(() => []), backend.listPlugins().catch(() => null)]);
    const overlays = await Promise.all(summaries.map((s) => backend.getOverlay(s.id).catch(() => null)));
    setRefs({ scenes: scenes?.collection.scenes ?? [], mixer: scenes?.mixer ?? [], overlays: overlays.filter((o): o is NonNullable<typeof o> => !!o), plugins: plugins?.plugins ?? [] });
  }, [backend]);

  useEffect(() => {
    backend
      .getAutomation()
      .then((d) => {
        setData(d);
        setSelected((s) => s ?? d.workflows[0]?.id ?? null);
      })
      .catch((e) => setError(toBackendError(e).message));
    void loadRefs();
  }, [backend, loadRefs]);

  // The run log and "running" marks update while the page is open.
  useEffect(() => {
    return whileVisible(() => {
      backend.getAutomation().then((d) => setData((old) => keepSame(old, d))).catch(() => {});
    }, 2000);
  }, [backend]);

  if (error) return <Notice tone="danger" title="Automation could not load">{error}</Notice>;
  if (!data) return <Spinner label="Loading automation…" />;

  const current = data.workflows.find((w) => w.id === selected) ?? null;

  async function create() {
    setCreateError(null);
    try {
      let d = data!;
      const firstScene = refs.scenes[0]?.id ?? "";
      for (const input of templateInput(template, firstScene)) {
        let name = input.name;
        for (let n = 2; d.workflows.some((w) => w.name.toLowerCase() === name.toLowerCase()); n++) name = `${input.name} ${n}`;
        d = await backend.createWorkflow({ ...input, name });
      }
      setData(d);
      setSelected(d.workflows[d.workflows.length - 1]?.id ?? null);
      setCreating(false);
    } catch (e) {
      setCreateError(toBackendError(e).message);
    }
  }

  return (
    <div>
      <PageHeader
        title="Automation"
        description="When something happens, do something: switch scenes on a raid, count deaths with a chat command or your voice, record every stream. Workflows run while Rogue Studio is open."
        actions={
          <Button variant="primary" icon={<Plus size={16} />} onClick={() => setCreating(true)}>
            New workflow
          </Button>
        }
      />
      <div className="grid gap-4 lg:grid-cols-[220px_minmax(0,1fr)] xl:grid-cols-[220px_minmax(0,1fr)_minmax(0,360px)]">
        <nav aria-label="Workflows" className="space-y-1">
          {data.workflows.length === 0 && (
            <div className="flex flex-col items-center gap-2 rounded-md border border-dashed border-line-strong p-6 text-center">
              <WorkflowIcon className="text-muted" size={24} />
              <p className="text-xs text-muted">No workflows yet.</p>
            </div>
          )}
          {data.workflows.map((w) => (
            <div key={w.id} className={cx("flex items-center gap-2 rounded-md border px-2.5 py-2", w.id === selected ? "border-accent bg-accent/10" : "border-line hover:bg-panel-2")}>
              <button type="button" className="min-w-0 flex-1 text-left" aria-current={w.id === selected ? "true" : undefined} onClick={() => setSelected(w.id)}>
                <span className={cx("block truncate text-sm font-medium", !w.enabled && "text-muted line-through")}>{w.name}</span>
                <span className="block truncate text-[11px] text-muted">{data.running.includes(w.id) ? "Running…" : w.enabled ? "On" : "Off"}</span>
              </button>
              <input
                type="checkbox"
                role="switch"
                aria-label={`${w.name} on`}
                checked={w.enabled}
                onChange={(e) => backend.setWorkflowEnabled(w.id, e.target.checked).then(setData).catch((err) => setError(toBackendError(err).message))}
              />
            </div>
          ))}
        </nav>
        <div className="min-w-0">
          {current ? (
            <WorkflowEditor
              key={current.id + current.updatedAt}
              workflow={current}
              refs={refs}
              running={data.running.includes(current.id)}
              hotkeyUnavailable={current.trigger.type === "hotkey" && data.unavailableHotkeys.includes(current.trigger.accelerator)}
              onSave={async (input) => setData(await backend.updateWorkflow(current.id, input))}
              onRun={async () => setData(await backend.runWorkflow(current.id))}
              onDelete={() => setConfirmDelete(current)}
            />
          ) : (
            <p className="text-sm text-muted">Create a workflow to get started. Templates cover common ideas.</p>
          )}
        </div>
        <aside className="min-w-0 space-y-4 lg:col-start-2 xl:col-start-auto">
          <VoicePanel workflows={data.workflows} />
          <RunLogSection data={data} setData={setData} runs={current ? data.runs.filter((r) => r.workflowId === current.id) : data.runs} />
          <Variables data={data} setData={setData} />
        </aside>
      </div>

      <Dialog
        open={creating}
        title="New workflow"
        onClose={() => setCreating(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setCreating(false)}>Cancel</Button>
            <Button variant="primary" onClick={create}>Create</Button>
          </>
        }
      >
        <fieldset className="space-y-1.5">
          <legend className="mb-1 text-xs text-muted">Start from</legend>
          {TEMPLATES.map((t) => (
            <label key={t.id} className={cx("flex cursor-pointer gap-2 rounded-md border px-3 py-2", template === t.id ? "border-accent bg-accent/10" : "border-line")}>
              <input type="radio" name="wf-template" checked={template === t.id} onChange={() => setTemplate(t.id)} />
              <span>
                <span className="block text-sm font-medium">{t.label}</span>
                <span className="block text-xs text-muted">{t.hint}</span>
              </span>
            </label>
          ))}
        </fieldset>
        {createError && <p role="alert" className="text-sm text-danger">{createError}</p>}
      </Dialog>

      <Dialog
        open={!!confirmDelete}
        title="Delete workflow?"
        onClose={() => setConfirmDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirmDelete(null)}>Cancel</Button>
            <Button
              variant="danger"
              onClick={async () => {
                if (!confirmDelete) return;
                const d = await backend.deleteWorkflow(confirmDelete.id);
                setData(d);
                setSelected(d.workflows[0]?.id ?? null);
                setConfirmDelete(null);
              }}
            >
              Delete
            </Button>
          </>
        }
      >
        <p>
          <strong>{confirmDelete?.name}</strong> will be deleted{confirmDelete?.trigger.type === "webhook" ? ", and its webhook address will stop working" : ""}.
        </p>
      </Dialog>
    </div>
  );
}
