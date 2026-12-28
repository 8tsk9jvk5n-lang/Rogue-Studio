import { ArrowDown, ArrowUp, Bell, Copy, Eye, EyeOff, Lock, LockOpen, Plus, Redo2, Trash2, Undo2, X } from "lucide-react";
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog, Field, Notice, Select, TextInput, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { ActivityKind, Overlay, OverlayRuntime, Widget, WidgetType } from "../../lib/types";
import { WidgetProperties } from "./WidgetProperties";
import { ACTIVITY_LABELS, ALL_ACTIVITIES, WIDGET_TYPES, newWidget, resizeBox, snapMove, typeLabel, type Box, type Guides, type Handle } from "./widgets";

const HANDLES: Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];
const HANDLE_POS: Record<Handle, string> = {
  nw: "-left-1.5 -top-1.5 cursor-nwse-resize",
  n: "left-1/2 -top-1.5 -translate-x-1/2 cursor-ns-resize",
  ne: "-right-1.5 -top-1.5 cursor-nesw-resize",
  e: "-right-1.5 top-1/2 -translate-y-1/2 cursor-ew-resize",
  se: "-right-1.5 -bottom-1.5 cursor-nwse-resize",
  s: "left-1/2 -bottom-1.5 -translate-x-1/2 cursor-ns-resize",
  sw: "-left-1.5 -bottom-1.5 cursor-nesw-resize",
  w: "-left-1.5 top-1/2 -translate-y-1/2 cursor-ew-resize",
};
const SNAP_PX = 6;
const HISTORY = 50;

type Save = "saved" | "saving" | "error";

export function overlayUrl(runtime: OverlayRuntime | null, id: string): string | null {
  return runtime?.server ? `${runtime.server.base}${id}?${runtime.server.keyQuery}` : null;
}

function AddWidgetDialog({ open, onClose, onAdd, onAddPlugin }: { open: boolean; onClose: () => void; onAdd: (t: WidgetType) => void; onAddPlugin: (plugin: string, widget: string) => void }) {
  const { backend } = useReadyApp();
  const [pluginWidgets, setPluginWidgets] = useState<{ plugin: string; widget: string; label: string }[]>([]);
  useEffect(() => {
    if (!open) return;
    backend.listPlugins().then(
      (d) => setPluginWidgets(d.plugins.flatMap((p) => p.manifest.widgets.map((w) => ({ plugin: p.manifest.id, widget: w.id, label: `${p.manifest.name} · ${w.name}` })))),
      () => setPluginWidgets([]),
    );
  }, [backend, open]);
  return (
    <Dialog open={open} title="Add widget" onClose={onClose}>
      {pluginWidgets.length > 0 && (
        <ul className="mb-3 grid gap-1.5" aria-label="Plugin widgets">
          {pluginWidgets.map((w) => (
            <li key={`${w.plugin}/${w.widget}`}>
              <button
                type="button"
                onClick={() => {
                  onAddPlugin(w.plugin, w.widget);
                  onClose();
                }}
                className="w-full rounded-md border border-accent/40 px-3 py-2 text-left hover:border-accent hover:bg-panel-2"
              >
                <span className="block text-sm font-medium">{w.label}</span>
                <span className="block text-xs text-muted">From a plugin. Shows in browser sources (custom code).</span>
              </button>
            </li>
          ))}
        </ul>
      )}
      <ul className="grid gap-1.5">
        {WIDGET_TYPES.map((w) => (
          <li key={w.type}>
            <button
              type="button"
              onClick={() => {
                onAdd(w.type);
                onClose();
              }}
              className="w-full rounded-md border border-line px-3 py-2 text-left hover:border-accent hover:bg-panel-2"
            >
              <span className="block text-sm font-medium">{w.label}</span>
              <span className="block text-xs text-muted">{w.hint}</span>
            </button>
          </li>
        ))}
      </ul>
    </Dialog>
  );
}

export function OverlayEditor({ initial, runtime, onSaved }: { initial: Overlay; runtime: OverlayRuntime | null; onSaved: (o: Overlay) => void }) {
  const { backend } = useReadyApp();
  const [doc, setDoc] = useState<Overlay>(initial);
  const [selected, setSelected] = useState<string | null>(null);
  const [save, setSave] = useState<Save>("saved");
  const [saveError, setSaveError] = useState<string | null>(null);
  const [guides, setGuides] = useState<Guides>({ x: [], y: [] });
  const [adding, setAdding] = useState(false);
  const [alertKind, setAlertKind] = useState<ActivityKind>("follow");
  const [copied, setCopied] = useState(false);
  const undo = useRef<Overlay[]>([]);
  const redo = useRef<Overlay[]>([]);
  const dirty = useRef(false);
  const latest = useRef(doc);
  latest.current = doc;
  const stage = useRef<HTMLDivElement>(null);
  const [scale, setScale] = useState(0.4);

  // Fit the canvas to the available width.
  useLayoutEffect(() => {
    const el = stage.current;
    if (!el) return;
    const fit = () => {
      const w = el.clientWidth || 800;
      setScale(Math.min(w / doc.width, 560 / doc.height, 1));
    };
    fit();
    const ro = typeof ResizeObserver !== "undefined" ? new ResizeObserver(fit) : null;
    ro?.observe(el);
    return () => ro?.disconnect();
  }, [doc.width, doc.height]);

  // Automation can change this overlay (goals, widget visibility). Take its
  // version unless an edit here is waiting to be saved.
  useEffect(
    () =>
      backend.onOverlayChanged((id) => {
        if (id !== latest.current.id || dirty.current) return;
        backend.getOverlay(id).then((o) => !dirty.current && setDoc(o)).catch(() => {});
      }),
    [backend],
  );

  // Autosave shortly after each change.
  useEffect(() => {
    if (!dirty.current) return;
    setSave("saving");
    const t = setTimeout(async () => {
      try {
        const saved = await backend.saveOverlay(latest.current);
        dirty.current = false;
        setSave("saved");
        setSaveError(null);
        onSaved(saved);
      } catch (e) {
        setSave("error");
        setSaveError(toBackendError(e).message);
      }
    }, 300);
    return () => clearTimeout(t);
  }, [doc, backend, onSaved]);

  /** Applies a change. `record`: false while dragging (the drag start was recorded). */
  const change = useCallback((fn: (o: Overlay) => Overlay, record = true) => {
    setDoc((o) => {
      if (record) {
        undo.current = [...undo.current.slice(-(HISTORY - 1)), o];
        redo.current = [];
      }
      dirty.current = true;
      return fn(o);
    });
  }, []);

  const patchWidget = useCallback((id: string, fn: (w: Widget) => Widget, record = true) => change((o) => ({ ...o, widgets: o.widgets.map((w) => (w.id === id ? fn(w) : w)) }), record), [change]);

  const step = (from: React.MutableRefObject<Overlay[]>, to: React.MutableRefObject<Overlay[]>) => {
    const prev = from.current.at(-1);
    if (!prev) return;
    from.current = from.current.slice(0, -1);
    to.current = [...to.current, latest.current];
    dirty.current = true;
    setDoc(prev);
  };

  const sel = doc.widgets.find((w) => w.id === selected) ?? null;

  function addWidget(t: WidgetType) {
    const w = newWidget(t, doc, doc.widgets);
    change((o) => ({ ...o, widgets: [...o.widgets, w] }));
    setSelected(w.id);
  }

  async function addPluginWidget(plugin: string, widget: string) {
    try {
      const code = await backend.pluginWidget(plugin, widget);
      const base = newWidget("custom", doc, doc.widgets);
      const width = Math.min(code.width, doc.width);
      const height = Math.min(code.height, doc.height);
      let name = code.name;
      for (let n = 2; doc.widgets.some((w) => w.name === name); n++) name = `${code.name} ${n}`;
      const w: Widget = { ...base, name, width, height, x: Math.round((doc.width - width) / 2), y: Math.round((doc.height - height) / 2), kind: { type: "custom", html: code.html, css: code.css, js: code.js } };
      change((o) => ({ ...o, widgets: [...o.widgets, w] }));
      setSelected(w.id);
    } catch (e) {
      setSaveError(toBackendError(e).message);
    }
  }

  function removeSelected() {
    if (!sel) return;
    change((o) => ({ ...o, widgets: o.widgets.filter((w) => w.id !== sel.id) }));
    setSelected(null);
  }

  function duplicateSelected() {
    if (!sel) return;
    let name = `${sel.name} copy`;
    for (let n = 2; doc.widgets.some((w) => w.name === name); n++) name = `${sel.name} copy ${n}`;
    const copy: Widget = { ...structuredClone(sel), id: crypto.randomUUID(), name, x: sel.x + 20, y: sel.y + 20, locked: false };
    change((o) => ({ ...o, widgets: [...o.widgets, copy] }));
    setSelected(copy.id);
  }

  function move(id: string, by: number) {
    change((o) => {
      const i = o.widgets.findIndex((w) => w.id === id);
      const j = i + by;
      if (i < 0 || j < 0 || j >= o.widgets.length) return o;
      const widgets = [...o.widgets];
      [widgets[i], widgets[j]] = [widgets[j], widgets[i]];
      return { ...o, widgets };
    });
  }

  // -------------------------------------------------------------- dragging

  function startDrag(e: ReactPointerEvent, w: Widget, handle: Handle | null) {
    e.stopPropagation();
    e.preventDefault();
    setSelected(w.id);
    stage.current?.focus();
    if (w.locked) return;
    const start: Box = { x: w.x, y: w.y, width: w.width, height: w.height };
    const others: Box[] = doc.widgets.filter((o) => o.id !== w.id && o.visible);
    const sx = e.clientX;
    const sy = e.clientY;
    let recorded = false;
    const onMove = (ev: PointerEvent) => {
      const dx = (ev.clientX - sx) / scale;
      const dy = (ev.clientY - sy) / scale;
      if (!recorded) {
        if (Math.abs(dx) + Math.abs(dy) < 1) return;
        undo.current = [...undo.current.slice(-(HISTORY - 1)), latest.current];
        redo.current = [];
        recorded = true;
      }
      // Alt turns snapping off.
      const threshold = ev.altKey ? 0 : SNAP_PX / scale;
      const r = handle
        ? resizeBox(start, handle, dx, dy, others, doc, threshold)
        : snapMove({ ...start, x: Math.round(start.x + dx), y: Math.round(start.y + dy) }, others, doc, threshold);
      setGuides(r.guides);
      patchWidget(w.id, (x) => ({ ...x, ...r.box, x: Math.round(r.box.x), y: Math.round(r.box.y) }), false);
    };
    const onUp = () => {
      setGuides({ x: [], y: [] });
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
  }

  function onKey(e: React.KeyboardEvent) {
    const mod = e.ctrlKey || e.metaKey;
    if (mod && e.key.toLowerCase() === "z") {
      e.preventDefault();
      if (e.shiftKey) step(redo, undo);
      else step(undo, redo);
      return;
    }
    if (mod && e.key.toLowerCase() === "y") {
      e.preventDefault();
      step(redo, undo);
      return;
    }
    if (!sel) return;
    if (mod && e.key.toLowerCase() === "d") {
      e.preventDefault();
      duplicateSelected();
      return;
    }
    if (e.key === "Delete" || e.key === "Backspace") {
      e.preventDefault();
      removeSelected();
      return;
    }
    const n = e.shiftKey ? 10 : 1;
    const d: Record<string, [number, number]> = { ArrowLeft: [-n, 0], ArrowRight: [n, 0], ArrowUp: [0, -n], ArrowDown: [0, n] };
    if (d[e.key] && !sel.locked) {
      e.preventDefault();
      patchWidget(sel.id, (w) => ({ ...w, x: w.x + d[e.key][0], y: w.y + d[e.key][1] }));
    }
  }

  const url = overlayUrl(runtime, doc.id);
  const hasCustom = doc.widgets.some((w) => w.kind.type === "custom");

  return (
    <div className="grid min-h-0 gap-4 xl:grid-cols-[minmax(0,1fr)_340px]">
      <div className="min-w-0 space-y-3">
        <div className="flex flex-wrap items-center gap-2">
          <Button variant="primary" size="sm" icon={<Plus size={14} />} onClick={() => setAdding(true)}>
            Add widget
          </Button>
          <Button size="sm" variant="ghost" icon={<Undo2 size={14} />} aria-label="Undo" title="Undo (Ctrl+Z)" disabled={undo.current.length === 0} onClick={() => step(undo, redo)} />
          <Button size="sm" variant="ghost" icon={<Redo2 size={14} />} aria-label="Redo" title="Redo (Ctrl+Shift+Z)" disabled={redo.current.length === 0} onClick={() => step(redo, undo)} />
          <span className="mx-1 h-5 w-px bg-line" />
          <Select aria-label="Alert to test" className="h-7 w-44 text-xs" value={alertKind} onChange={(e) => setAlertKind(e.target.value as ActivityKind)} options={ALL_ACTIVITIES.map((k) => ({ value: k, label: ACTIVITY_LABELS[k] }))} />
          <Button size="sm" icon={<Bell size={14} />} onClick={() => backend.overlayTestAlert(doc.id, alertKind).catch(() => {})}>
            Test alert
          </Button>
          <Button size="sm" variant="ghost" icon={<X size={14} />} onClick={() => backend.overlayClearAlerts().catch(() => {})}>
            Clear alerts
          </Button>
          <span className="ml-auto text-xs text-muted" role="status" aria-label="Save status">
            {save === "saving" ? "Saving…" : save === "error" ? <span className="text-danger">Not saved</span> : "All changes saved"}
          </span>
        </div>
        {saveError && <Notice tone="danger" title="This change could not be saved">{saveError}</Notice>}

        <div ref={stage} tabIndex={0} onKeyDown={onKey} className="relative w-full outline-none" aria-label="Overlay canvas" role="application">
          <div
            className="relative overflow-hidden rounded-md border border-line-strong"
            style={{
              width: doc.width * scale,
              height: doc.height * scale,
              backgroundColor: "#16171c",
              backgroundImage: "linear-gradient(45deg,#1d1e24 25%,transparent 25%),linear-gradient(-45deg,#1d1e24 25%,transparent 25%),linear-gradient(45deg,transparent 75%,#1d1e24 75%),linear-gradient(-45deg,transparent 75%,#1d1e24 75%)",
              backgroundSize: "24px 24px",
              backgroundPosition: "0 0,0 12px,12px -12px,-12px 0",
            }}
            onPointerDown={() => setSelected(null)}
          >
            {url && (
              <iframe
                title="Overlay preview"
                src={url}
                className="pointer-events-none absolute left-0 top-0 origin-top-left border-0"
                style={{ width: doc.width, height: doc.height, transform: `scale(${scale})`, colorScheme: "normal" }}
              />
            )}
            {doc.widgets.map((w) => {
              const isSel = w.id === selected;
              return (
                <div
                  key={w.id}
                  data-testid={`widget-${w.name}`}
                  onPointerDown={(e) => startDrag(e, w, null)}
                  className={cx(
                    "absolute select-none",
                    w.locked ? "cursor-default" : "cursor-move",
                    isSel ? "outline outline-2 outline-accent" : "outline outline-1 outline-dashed outline-white/25 hover:outline-white/60",
                    !w.visible && "opacity-40",
                  )}
                  style={{ left: w.x * scale, top: w.y * scale, width: w.width * scale, height: w.height * scale }}
                >
                  <span className={cx("absolute -top-5 left-0 max-w-full truncate rounded px-1 text-[10px] leading-4", isSel ? "bg-accent text-white" : "bg-black/60 text-white/80")}>
                    {w.name}
                    {w.locked && " 🔒"}
                  </span>
                  {!url && <span className="absolute inset-0 flex items-center justify-center text-[10px] text-white/50">{typeLabel(w.kind.type)}</span>}
                  {isSel && !w.locked && HANDLES.map((h) => <span key={h} onPointerDown={(e) => startDrag(e, w, h)} className={cx("absolute size-3 rounded-sm border border-white bg-accent", HANDLE_POS[h])} />)}
                </div>
              );
            })}
            {guides.x.map((x) => <span key={`gx${x}`} className="pointer-events-none absolute top-0 h-full w-px bg-pink-400" style={{ left: x * scale }} />)}
            {guides.y.map((y) => <span key={`gy${y}`} className="pointer-events-none absolute left-0 h-px w-full bg-pink-400" style={{ top: y * scale }} />)}
          </div>
        </div>
        <p className="text-xs text-muted">
          Drag to move, drag the corners to resize; edges snap to the canvas and other widgets (hold Alt to stop snapping). Arrow keys nudge (Shift: 10 px), Delete removes, Ctrl+D duplicates, Ctrl+Z undoes.
        </p>
        {!url && <Notice tone="info" title="Live preview unavailable">{runtime?.serverError ?? "The live preview shows in the desktop app. The outlines above still show where each widget sits."}</Notice>}

        <section className="rounded-md border border-line p-3">
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">Use in OBS, Meld or another app</h3>
          {url ? (
            <>
              <div className="flex gap-2">
                <TextInput readOnly aria-label="Browser source address" value={url} className="font-mono text-xs" onFocus={(e) => e.currentTarget.select()} />
                <Button
                  size="sm"
                  icon={<Copy size={14} />}
                  onClick={async () => {
                    try {
                      await navigator.clipboard.writeText(url);
                      setCopied(true);
                      setTimeout(() => setCopied(false), 1500);
                    } catch {
                      setCopied(false);
                    }
                  }}
                >
                  {copied ? "Copied" : "Copy"}
                </Button>
              </div>
              <p className="mt-2 text-xs text-muted">
                Add a Browser source with this address, size {doc.width} × {doc.height}. It works while Rogue Studio is open, on this computer only. In Rogue Studio's own scenes, add the overlay as a source in Studio instead.
                {hasCustom && " Custom code widgets show only in browser sources."}
              </p>
            </>
          ) : (
            <p className="text-xs text-muted">{runtime?.serverError ?? "The address appears once Rogue Studio's local overlay server has started."}</p>
          )}
        </section>
      </div>

      <aside className="min-w-0 space-y-4">
        <section className="rounded-md border border-line p-3">
          <h3 className="mb-2 text-xs font-semibold uppercase tracking-wide text-muted">Layers</h3>
          {doc.widgets.length === 0 ? (
            <p className="text-xs text-muted">No widgets yet. Use Add widget.</p>
          ) : (
            <ul className="space-y-0.5" aria-label="Layers">
              {[...doc.widgets].reverse().map((w, ri) => {
                const i = doc.widgets.length - 1 - ri;
                return (
                  <li key={w.id} className={cx("flex items-center gap-1 rounded px-1.5 py-1 text-xs", w.id === selected ? "bg-accent/20" : "hover:bg-panel-2")}>
                    <button type="button" className="min-w-0 flex-1 truncate text-left" onClick={() => setSelected(w.id)} aria-pressed={w.id === selected}>
                      {w.name} <span className="text-muted">· {typeLabel(w.kind.type)}</span>
                    </button>
                    <button type="button" aria-label={w.visible ? `Hide ${w.name}` : `Show ${w.name}`} className="rounded p-1 text-muted hover:text-fg" onClick={() => patchWidget(w.id, (x) => ({ ...x, visible: !x.visible }))}>
                      {w.visible ? <Eye size={13} /> : <EyeOff size={13} />}
                    </button>
                    <button type="button" aria-label={w.locked ? `Unlock ${w.name}` : `Lock ${w.name}`} className="rounded p-1 text-muted hover:text-fg" onClick={() => patchWidget(w.id, (x) => ({ ...x, locked: !x.locked }))}>
                      {w.locked ? <Lock size={13} /> : <LockOpen size={13} />}
                    </button>
                    <button type="button" aria-label={`Move ${w.name} up`} disabled={i === doc.widgets.length - 1} className="rounded p-1 text-muted hover:text-fg disabled:opacity-30" onClick={() => move(w.id, 1)}>
                      <ArrowUp size={13} />
                    </button>
                    <button type="button" aria-label={`Move ${w.name} down`} disabled={i === 0} className="rounded p-1 text-muted hover:text-fg disabled:opacity-30" onClick={() => move(w.id, -1)}>
                      <ArrowDown size={13} />
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
        </section>

        <section className="rounded-md border border-line p-3">
          {sel ? (
            <>
              <WidgetProperties widget={sel} fonts={runtime?.fonts ?? []} onChange={(fn) => patchWidget(sel.id, fn)} />
              <div className="mt-4 flex gap-2 border-t border-line pt-3">
                <Button size="sm" icon={<Copy size={14} />} onClick={duplicateSelected}>
                  Duplicate
                </Button>
                <Button size="sm" variant="danger" icon={<Trash2 size={14} />} onClick={removeSelected}>
                  Remove widget
                </Button>
              </div>
            </>
          ) : (
            <div className="space-y-3">
              <h2 className="text-sm font-semibold">Overlay</h2>
              <Field label="Name" htmlFor="ov-name">
                <TextInput id="ov-name" value={doc.name} maxLength={80} onChange={(e) => change((o) => ({ ...o, name: e.target.value }))} />
              </Field>
              <div className="grid grid-cols-2 gap-2">
                <Field label="Width" htmlFor="ov-w">
                  <TextInput id="ov-w" type="number" min={16} max={7680} value={doc.width} onChange={(e) => Number(e.target.value) >= 16 && change((o) => ({ ...o, width: Math.min(7680, Math.round(Number(e.target.value))) }))} />
                </Field>
                <Field label="Height" htmlFor="ov-h">
                  <TextInput id="ov-h" type="number" min={16} max={4320} value={doc.height} onChange={(e) => Number(e.target.value) >= 16 && change((o) => ({ ...o, height: Math.min(4320, Math.round(Number(e.target.value))) }))} />
                </Field>
              </div>
              <p className="text-xs text-muted">Select a widget on the canvas or in Layers to edit it.</p>
            </div>
          )}
        </section>
      </aside>
      <AddWidgetDialog open={adding} onClose={() => setAdding(false)} onAdd={addWidget} onAddPlugin={addPluginWidget} />
    </div>
  );
}
