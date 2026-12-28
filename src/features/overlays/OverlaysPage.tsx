import { Copy, Layers, Plus, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog, Field, Notice, PageHeader, Segmented, Spinner, TextInput, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Overlay, OverlayRuntime, OverlaySummary, OverlayTemplate } from "../../lib/types";
import { OverlayEditor } from "./OverlayEditor";

const TEMPLATES: { value: OverlayTemplate; label: string }[] = [
  { value: "chatAndAlerts", label: "Chat + alerts" },
  { value: "startingSoon", label: "Starting soon" },
  { value: "blank", label: "Blank" },
];

function NameDialog({ title, open, initial, size, onClose, onSubmit }: {
  title: string;
  open: boolean;
  initial: string;
  size?: [number, number];
  onClose: () => void;
  onSubmit: (name: string, width: number, height: number, template: OverlayTemplate) => Promise<void>;
}) {
  const [name, setName] = useState(initial);
  const [w, setW] = useState(size?.[0] ?? 1920);
  const [h, setH] = useState(size?.[1] ?? 1080);
  const [template, setTemplate] = useState<OverlayTemplate>("chatAndAlerts");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    if (open) {
      setName(initial);
      setError(null);
      if (size) {
        setW(size[0]);
        setH(size[1]);
      }
    }
  }, [open, initial, size]);
  async function submit() {
    setBusy(true);
    setError(null);
    try {
      await onSubmit(name.trim(), w, h, template);
      onClose();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }
  return (
    <Dialog
      open={open}
      title={title}
      onClose={onClose}
      footer={
        <>
          <Button variant="ghost" onClick={onClose}>Cancel</Button>
          <Button variant="primary" busy={busy} onClick={submit}>{size ? "Create" : "Duplicate"}</Button>
        </>
      }
    >
      <Field label="Name" htmlFor="ovd-name">
        <TextInput id="ovd-name" value={name} maxLength={80} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && submit()} />
      </Field>
      {size && (
        <>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Width" htmlFor="ovd-w">
              <TextInput id="ovd-w" type="number" min={16} max={7680} value={w} onChange={(e) => setW(Math.round(Number(e.target.value)))} />
            </Field>
            <Field label="Height" htmlFor="ovd-h">
              <TextInput id="ovd-h" type="number" min={16} max={4320} value={h} onChange={(e) => setH(Math.round(Number(e.target.value)))} />
            </Field>
          </div>
          <p className="-mt-2 text-xs text-muted">Your canvas size is filled in. Use the same size for the browser source.</p>
          <Segmented label="Start from" value={template} onChange={setTemplate} options={TEMPLATES} />
        </>
      )}
      {error && <p role="alert" className="text-sm text-danger">{error}</p>}
    </Dialog>
  );
}

export function OverlaysPage() {
  const { backend } = useReadyApp();
  const [list, setList] = useState<OverlaySummary[] | null>(null);
  const [current, setCurrent] = useState<Overlay | null>(null);
  const [runtime, setRuntime] = useState<OverlayRuntime | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [creating, setCreating] = useState(false);
  const [duplicating, setDuplicating] = useState<OverlaySummary | null>(null);
  const [confirmDelete, setConfirmDelete] = useState<OverlaySummary | null>(null);
  const [deleteError, setDeleteError] = useState<string | null>(null);

  const open = useCallback(
    async (id: string) => {
      try {
        setCurrent(await backend.getOverlay(id));
      } catch (e) {
        setError(toBackendError(e).message);
      }
    },
    [backend],
  );

  useEffect(() => {
    backend
      .listOverlays()
      .then((l) => {
        setList(l);
        if (l[0]) void open(l[0].id);
      })
      .catch((e) => setError(toBackendError(e).message));
  }, [backend, open]);

  // The local server and the font list become ready shortly after start.
  useEffect(() => {
    let stop = false;
    let timer: ReturnType<typeof setTimeout>;
    const load = async () => {
      try {
        const r = await backend.overlayRuntime();
        if (stop) return;
        setRuntime(r);
        if ((!r.server && !r.serverError) || r.fonts.length === 0) timer = setTimeout(load, 1500);
      } catch {
        if (!stop) timer = setTimeout(load, 3000);
      }
    };
    void load();
    return () => {
      stop = true;
      clearTimeout(timer);
    };
  }, [backend]);

  const onSaved = useCallback((o: Overlay) => {
    setList((l) => l?.map((s) => (s.id === o.id ? { ...s, name: o.name, width: o.width, height: o.height, widgetCount: o.widgets.length, updatedAt: o.updatedAt } : s)) ?? l);
  }, []);

  if (error) return <Notice tone="danger" title="Overlays could not load">{error}</Notice>;
  if (!list) return <Spinner label="Loading overlays…" />;

  return (
    <div>
      <PageHeader
        title="Overlays"
        description="Chat, alerts, goals, countdowns and more, drawn over your stream. Add an overlay to a scene in Studio, or to OBS and other apps as a browser source."
        actions={
          <Button variant="primary" icon={<Plus size={16} />} onClick={() => setCreating(true)}>
            New overlay
          </Button>
        }
      />
      {list.length === 0 ? (
        <div className="flex flex-col items-center gap-3 rounded-lg border border-dashed border-line-strong p-10 text-center">
          <Layers className="text-muted" size={32} />
          <p className="text-sm text-muted">No overlays yet. Start from a template with chat and alerts, or a blank canvas.</p>
          <Button variant="primary" icon={<Plus size={16} />} onClick={() => setCreating(true)}>
            New overlay
          </Button>
        </div>
      ) : (
        <div className="grid gap-4 lg:grid-cols-[200px_minmax(0,1fr)]">
          <nav aria-label="Overlays" className="space-y-1">
            {list.map((o) => (
              <div key={o.id} className={cx("group rounded-md border px-2.5 py-2", current?.id === o.id ? "border-accent bg-accent/10" : "border-line hover:bg-panel-2")}>
                <button type="button" className="block w-full text-left" onClick={() => open(o.id)} aria-current={current?.id === o.id ? "true" : undefined}>
                  <span className="block truncate text-sm font-medium">{o.name}</span>
                  <span className="block text-[11px] text-muted">
                    {o.width} × {o.height} · {o.widgetCount} widget{o.widgetCount === 1 ? "" : "s"}
                  </span>
                </button>
                <div className="mt-1 flex gap-1">
                  <Button size="sm" variant="ghost" icon={<Copy size={12} />} aria-label={`Duplicate ${o.name}`} onClick={() => setDuplicating(o)} />
                  <Button
                    size="sm"
                    variant="ghost"
                    icon={<Trash2 size={12} />}
                    aria-label={`Delete ${o.name}`}
                    onClick={() => {
                      setDeleteError(null);
                      setConfirmDelete(o);
                    }}
                  />
                </div>
              </div>
            ))}
          </nav>
          <div className="min-w-0">{current ? <OverlayEditor key={current.id} initial={current} runtime={runtime} onSaved={onSaved} /> : <Spinner label="Opening…" />}</div>
        </div>
      )}

      <NameDialog
        title="New overlay"
        open={creating}
        initial={`Overlay ${list.length + 1}`}
        size={runtime?.canvas ?? [1920, 1080]}
        onClose={() => setCreating(false)}
        onSubmit={async (name, w, h, t) => {
          const o = await backend.createOverlay(name, w, h, t);
          setList(await backend.listOverlays());
          setCurrent(o);
        }}
      />
      <NameDialog
        title="Duplicate overlay"
        open={!!duplicating}
        initial={duplicating ? `${duplicating.name} copy` : ""}
        onClose={() => setDuplicating(null)}
        onSubmit={async (name) => {
          if (!duplicating) return;
          const o = await backend.duplicateOverlay(duplicating.id, name);
          setList(await backend.listOverlays());
          setCurrent(o);
        }}
      />
      <Dialog
        open={!!confirmDelete}
        title="Delete overlay?"
        onClose={() => setConfirmDelete(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirmDelete(null)}>Cancel</Button>
            <Button
              variant="danger"
              onClick={async () => {
                if (!confirmDelete) return;
                try {
                  const l = await backend.deleteOverlay(confirmDelete.id);
                  setList(l);
                  setConfirmDelete(null);
                  if (current?.id === confirmDelete.id) {
                    setCurrent(null);
                    if (l[0]) void open(l[0].id);
                  }
                } catch (e) {
                  setDeleteError(toBackendError(e).message);
                }
              }}
            >
              Delete
            </Button>
          </>
        }
      >
        <p>
          <strong>{confirmDelete?.name}</strong> and its widgets will be deleted. Browser sources using it will show a "deleted" message.
        </p>
        {deleteError && <p role="alert" className="text-sm text-danger">{deleteError}</p>}
      </Dialog>
    </div>
  );
}
