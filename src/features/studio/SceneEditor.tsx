import {
  ArrowDown,
  ArrowDownToLine,
  ArrowUp,
  ArrowUpToLine,
  Copy,
  Crosshair,
  Download,
  Eye,
  EyeOff,
  FolderMinus,
  FolderPlus,
  Lock,
  LockOpen,
  Maximize,
  PanelRight,
  Pencil,
  Plus,
  Scan,
  Trash2,
  Upload,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState, type MouseEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog, Field, Notice, Select, Spinner, TextInput } from "../../components/ui";
import { Menu, type MenuAt, type MenuItem } from "../../components/ui/Menu";
import { toBackendError } from "../../lib/backend";
import type { PlacedLayer, SceneItem, ScenesState, SourceSpec, Transform } from "../../lib/types";
import { AddSourceDialog } from "./AddSourceDialog";
import { ControlsDock } from "./ControlsDock";
import { Dock, IconButton } from "./Dock";
import { fileName, fileTitle } from "./FileField";
import { sourceForFile } from "./files";
import { centred, originalSize } from "./geometry";
import { LayerFrame } from "./LayerFrame";
import { LayerList } from "./LayerList";
import { bottomFirst, drop, freeFolderName, intoNewFolder, renameFolder, sameOrder, step, topFirst, type Picked } from "./layers";
import { MixerDock } from "./MixerDock";
import { PreviewPanel } from "./PreviewPanel";
import { SceneDock } from "./SceneDock";
import { KIND_META } from "./sourceKinds";
import { PropertiesPanel } from "./SourceProperties";
import { TransitionDock } from "./TransitionDock";
import { useSceneLayout } from "./useSceneLayout";

type NameDialog =
  | { kind: "rename"; sceneId: string; value: string; folder: string }
  | { kind: "duplicate"; sceneId: string; value: string }
  | { kind: "collection"; value: string }
  | null;

/** Shortest time between two places sent while dragging: the preview shows about 10 pictures a second. */
const PLACE_MS = 80;

export function SceneEditor() {
  const { backend, isPro, engine } = useReadyApp();
  const [st, setSt] = useState<ScenesState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [renaming, setRenaming] = useState<Picked | null>(null);
  const [adding, setAdding] = useState(false);
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const [removing, setRemoving] = useState<{ what: "scene" | "source"; id: string; name: string } | null>(null);
  const [details, setDetails] = useState(true);
  const [dropping, setDropping] = useState(false);
  const [nameDialog, setNameDialog] = useState<NameDialog>(null);
  const [dialogError, setDialogError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  useEffect(() => {
    backend.getScenes().then(setSt).catch((e) => setError(toBackendError(e).message));
    // Automation can switch scenes or change sources; show it.
    return backend.onScenesChanged(() => {
      backend.getScenes().then(setSt).catch(() => {});
    });
  }, [backend]);

  const run = useCallback(
    async (fn: () => Promise<ScenesState>) => {
      setError(null);
      try {
        setSt(await fn());
        return true;
      } catch (e) {
        setError(toBackendError(e).message);
        return false;
      }
    },
    [],
  );

  const layout = useSceneLayout(st);
  const editing = st ? (st.studioSceneId ?? st.activeSceneId) : null;

  const add = useCallback(
    async (spec: SourceSpec, name?: string) => {
      if (!editing) return;
      const next = await backend.addSceneItem(editing, spec, name);
      setSt(next);
      const added = next.collection.scenes.find((s) => s.id === editing)?.items.at(-1);
      if (added) setPicked({ layer: added.id });
    },
    [backend, editing],
  );

  // Files dropped from the computer onto the window.
  useEffect(
    () =>
      backend.onFileDrop((e) => {
        setDropping(e.type === "over");
        if (e.type !== "drop" || e.paths.length === 0) return;
        void (async () => {
          setError(null);
          const no: string[] = [];
          try {
            for (const path of e.paths) {
              const spec = sourceForFile(path);
              if (spec) await add(spec, fileTitle(path));
              else no.push(fileName(path));
            }
            if (no.length) setError(`Rogue Studio can't show this kind of file: ${no.join(", ")}. Use images, videos or sounds.`);
          } catch (err) {
            setError(toBackendError(err).message);
          }
        })();
      }),
    [backend, add],
  );

  // While a layer is dragged, only its newest place is sent, one at a time.
  const waiting = useRef<{ id: string; transform: Transform } | null>(null);
  const sending = useRef<Promise<void> | null>(null);
  const place = useCallback(
    (id: string, transform: Transform, done: boolean) => {
      waiting.current = { id, transform };
      sending.current ??= (async () => {
        while (waiting.current) {
          const next = waiting.current;
          waiting.current = null;
          if (!(await run(() => backend.updateSceneItem(next.id, { transform: next.transform })))) break;
          if (waiting.current) await new Promise((r) => setTimeout(r, PLACE_MS));
        }
        waiting.current = null;
        sending.current = null;
      })();
      return done ? sending.current : Promise.resolve();
    },
    [backend, run],
  );

  if (!st) return error ? <Notice tone="danger" title="Scenes could not be loaded">{error}</Notice> : <Spinner label="Loading scenes…" />;

  const scenes = st.collection.scenes;
  const studio = st.studioSceneId !== null;
  // In Studio mode you edit the off-air scene; otherwise the live one.
  const editingId = st.studioSceneId ?? st.activeSceneId;
  const activeIdx = scenes.findIndex((s) => s.id === editingId);
  const active = scenes[activeIdx];
  const items = active?.items ?? [];
  const order = topFirst(items);
  const selected = (picked && "layer" in picked && items.find((i) => i.id === picked.layer)) || null;
  const folder = picked && "folder" in picked && order.some((l) => l.folder === picked.folder) ? picked.folder : null;
  const chosen = selected || folder !== null ? picked : null;

  function moveScene(dir: -1 | 1) {
    const ids = scenes.map((s) => s.id);
    const j = activeIdx + dir;
    [ids[activeIdx], ids[j]] = [ids[j], ids[activeIdx]];
    void run(() => backend.reorderScenes(ids));
  }

  const arrange = (next: PlacedLayer[]) => (sameOrder(next, order) ? Promise.resolve(true) : run(() => backend.arrangeSceneItems(active.id, bottomFirst(next))));
  const canStep = (dir: -1 | 1) => chosen !== null && !sameOrder(step(order, chosen, dir), order);

  async function newFolder(id: string) {
    const name = freeFolderName(order);
    if (await arrange(intoNewFolder(order, id, name))) setPicked({ folder: name });
  }

  async function nameFolder(from: string, to: string) {
    if (order.some((l) => l.folder === to)) return setError(`There is already a folder called "${to}" here.`);
    if (await arrange(renameFolder(order, from, to))) setPicked({ folder: to });
  }

  /** A folder goes at once and keeps what's in it; for a source, this asks first. */
  async function removeChosen() {
    if (selected) return setRemoving({ what: "source", id: selected.id, name: selected.name });
    if (folder !== null && (await arrange(renameFolder(order, folder, null)))) setPicked(null);
  }

  async function removeIt() {
    if (!removing) return;
    const { what, id } = removing;
    setRemoving(null);
    if ((await run(() => (what === "scene" ? backend.deleteScene(id) : backend.removeSceneItem(id)))) && what === "source") setPicked(null);
  }

  async function duplicate(it: SceneItem) {
    setError(null);
    try {
      const made = await backend.addSceneItem(active.id, it.source, `${it.name} copy`.slice(0, 64));
      const id = made.collection.scenes.find((s) => s.id === active.id)!.items.at(-1)!.id;
      setSt(await backend.updateSceneItem(id, { transform: it.transform, audio: it.audio, filters: it.filters, visible: it.visible }));
      setPicked({ layer: id });
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  function layerMenu(it: SceneItem): MenuItem[] {
    const size = layout?.layers.find((l) => l.id === it.id);
    const put = (transform: Transform) => void run(() => backend.updateSceneItem(it.id, { transform }));
    const cannot = !size || !layout || it.locked;
    const me = { layer: it.id };
    return [
      { label: "Rename", icon: <Pencil className="size-3.5" />, onClick: () => setRenaming(me) },
      { label: "Duplicate", icon: <Copy className="size-3.5" />, onClick: () => void duplicate(it) },
      { label: "Put in a new folder", icon: <FolderPlus className="size-3.5" />, onClick: () => void newFolder(it.id) },
      "line",
      { label: "Fit to screen", icon: <Maximize className="size-3.5" />, disabled: cannot || it.transform.fit, onClick: () => put({ ...it.transform, fit: true, rotation: 0 }) },
      { label: "Original size", icon: <Scan className="size-3.5" />, disabled: cannot, onClick: () => size && layout && put(originalSize(it.transform, size, layout)) },
      { label: "Put in the middle", icon: <Crosshair className="size-3.5" />, disabled: cannot, onClick: () => size && layout && put(centred(it.transform, size, layout)) },
      "line",
      { label: "Bring to the front", icon: <ArrowUpToLine className="size-3.5" />, onClick: () => void arrange([{ id: it.id, folder: null }, ...order.filter((l) => l.id !== it.id)]) },
      { label: "Send to the back", icon: <ArrowDownToLine className="size-3.5" />, onClick: () => void arrange(drop(order, me, { at: "end" })) },
      "line",
      { label: it.visible ? "Hide" : "Show", icon: it.visible ? <EyeOff className="size-3.5" /> : <Eye className="size-3.5" />, onClick: () => void run(() => backend.updateSceneItem(it.id, { visible: !it.visible })) },
      { label: it.locked ? "Unlock" : "Lock", icon: it.locked ? <LockOpen className="size-3.5" /> : <Lock className="size-3.5" />, onClick: () => void run(() => backend.updateSceneItem(it.id, { locked: !it.locked })) },
      "line",
      { label: "Remove…", icon: <Trash2 className="size-3.5" />, danger: true, onClick: () => setRemoving({ what: "source", id: it.id, name: it.name }) },
    ];
  }

  function openMenu(p: Picked, e: MouseEvent) {
    e.preventDefault();
    setPicked(p);
    const it = "layer" in p ? items.find((i) => i.id === p.layer) : undefined;
    if (it) return setMenu({ x: e.clientX, y: e.clientY, label: it.name, items: layerMenu(it) });
    if (!("folder" in p)) return;
    setMenu({
      x: e.clientX,
      y: e.clientY,
      label: p.folder,
      items: [
        { label: "Rename", icon: <Pencil className="size-3.5" />, onClick: () => setRenaming(p) },
        { label: "Remove folder, keep its sources", icon: <FolderMinus className="size-3.5" />, onClick: () => void arrange(renameFolder(order, p.folder, null)) },
      ],
    });
  }

  async function submitName() {
    if (!nameDialog) return;
    setDialogError(null);
    try {
      const v = nameDialog.value;
      let next: ScenesState;
      if (nameDialog.kind === "rename") {
        const scene = st!.collection.scenes.find((x) => x.id === nameDialog.sceneId);
        next = v !== scene?.name ? await backend.renameScene(nameDialog.sceneId, v) : st!;
        if ((scene?.folder ?? "") !== nameDialog.folder.trim()) next = await backend.setSceneFolder(nameDialog.sceneId, nameDialog.folder.trim() || null);
      } else if (nameDialog.kind === "duplicate") {
        next = await backend.duplicateScene(nameDialog.sceneId, v);
      } else {
        next = await backend.createCollection(v);
      }
      setSt(next);
      setNameDialog(null);
    } catch (e) {
      setDialogError(toBackendError(e).message);
    }
  }

  const frame = layout && (
    <LayerFrame layout={layout} items={items} picked={selected?.id ?? null} onPick={(id) => setPicked(id === null ? null : { layer: id })} onMenu={(id, e) => openMenu({ layer: id }, e)} onChange={place} />
  );
  const canvas = layout ?? undefined;
  const live = scenes.find((s) => s.id === st.activeSceneId);

  return (
    <div className="flex h-full min-h-[38rem] flex-col gap-2">
      <div className="flex min-h-8 shrink-0 items-center gap-3">
        <h1 className="text-lg font-semibold tracking-tight">Studio</h1>
        {error && <p role="alert" className="min-w-0 truncate text-sm text-danger" title={error}>{error}</p>}
        {notice && <p role="status" className="text-xs text-success">{notice}</p>}
        <span className="flex-1" />
        {isPro && (
          <div className="flex items-center gap-1">
            <Select
              aria-label="Scene collection"
              className="h-8 w-44 text-xs"
              value={st.collection.id}
              onChange={(e) => run(() => backend.setActiveCollection(e.target.value))}
              options={st.collections.map((c) => ({ value: c.id, label: c.name }))}
            />
            <Button size="sm" variant="ghost" aria-label="New scene collection" onClick={() => { setDialogError(null); setNameDialog({ kind: "collection", value: "" }); }}>
              <Plus className="size-3.5" />
            </Button>
            <Button
              size="sm"
              variant="ghost"
              aria-label="Export scene collection"
              onClick={async () => {
                setError(null);
                setNotice(null);
                try {
                  if (await backend.exportCollection(st.collection.id, st.collection.name)) setNotice(`Exported “${st.collection.name}”.`);
                } catch (e) {
                  setError(toBackendError(e).message);
                }
              }}
            >
              <Download className="size-3.5" />
            </Button>
            <Button
              size="sm"
              variant="ghost"
              aria-label="Import scene collection"
              onClick={async () => {
                setError(null);
                setNotice(null);
                try {
                  const next = await backend.importCollection();
                  if (next) {
                    setSt(next);
                    setNotice(`Imported “${next.collection.name}”.`);
                  }
                } catch (e) {
                  setError(toBackendError(e).message);
                }
              }}
            >
              <Upload className="size-3.5" />
            </Button>
          </div>
        )}
        <Button size="sm" variant="ghost" aria-pressed={details} icon={<PanelRight className="size-3.5" />} onClick={() => setDetails(!details)}>
          {details ? "Hide properties" : "Show properties"}
        </Button>
      </div>
      {(engine.state === "notInstalled" || engine.state === "failed") && (
        <Notice tone="warning" title="The media engine is not available">
          {engine.state === "notInstalled" ? engine.reason : engine.message} Rogue Studio will not show a pretend preview or invented device list in the meantime.
        </Notice>
      )}
      {st.engineWarning && <Notice tone="warning" title="Part of this scene is unavailable">{st.engineWarning}</Notice>}

      <div className="flex min-h-0 flex-1 gap-2">
        <div className="relative min-w-0 flex-1 rounded-lg border border-line bg-panel p-3">
          {studio ? (
            <div className="grid h-full grid-cols-[minmax(0,1fr)_auto_minmax(0,1fr)] items-center gap-3">
              <PreviewPanel feed="studio" title={`Preview · ${active?.name ?? ""}`} compact canvas={canvas}>{frame}</PreviewPanel>
              <Button variant="primary" onClick={() => run(() => backend.studioTransition())}>Transition →</Button>
              <PreviewPanel title={`Program · ${live?.name ?? ""}`} compact canvas={canvas} />
            </div>
          ) : (
            <PreviewPanel canvas={canvas}>{frame}</PreviewPanel>
          )}
          {dropping && (
            <div className="pointer-events-none absolute inset-0 z-10 flex items-center justify-center rounded-lg border-2 border-dashed border-accent-bright bg-bg/80 text-base font-medium">
              Drop images, videos or sounds here
            </div>
          )}
        </div>
        {details && (
          <section aria-label="Properties" className="flex w-72 shrink-0 flex-col rounded-lg border border-line bg-panel">
            <h2 className="shrink-0 truncate border-b border-line px-3 py-2 text-xs font-semibold">{selected ? `Properties of “${selected.name}”` : "Properties"}</h2>
            <div className="min-h-0 flex-1 overflow-y-auto p-3">
              {selected ? <PropertiesPanel item={selected} run={run} /> : <p className="text-sm text-muted">Choose a source, in the list or in the preview, to change it here.</p>}
            </div>
          </section>
        )}
      </div>

      <div className="grid h-60 shrink-0 grid-cols-[minmax(10.5rem,1fr)_minmax(11rem,1.35fr)_minmax(9rem,1.5fr)_minmax(7.5rem,0.9fr)_minmax(10rem,0.95fr)] gap-2">
        <SceneDock
          scenes={scenes}
          editingId={editingId}
          liveId={studio ? st.activeSceneId : null}
          onOpen={(id) => void run(() => (studio ? backend.setStudioScene(id) : backend.setActiveScene(id)))}
          onAdd={() => void run(() => backend.createScene())}
          onMove={moveScene}
          onRename={(s) => { setDialogError(null); setNameDialog({ kind: "rename", sceneId: s.id, value: s.name, folder: s.folder ?? "" }); }}
          onDuplicate={(s) => { setDialogError(null); setNameDialog({ kind: "duplicate", sceneId: s.id, value: `${s.name} copy` }); }}
          onRemove={(s) => setRemoving({ what: "scene", id: s.id, name: s.name })}
          onMenu={(items, label, e) => setMenu({ x: e.clientX, y: e.clientY, label, items })}
        />
        <Dock
          title="Sources"
          tools={
            <>
              <IconButton label="Add source" strong onClick={() => setAdding(true)}><Plus className="size-4" /></IconButton>
              <IconButton label={folder !== null ? "Remove folder, keep its sources" : "Remove source"} disabled={!chosen} onClick={() => void removeChosen()}>
                {folder !== null ? <FolderMinus className="size-4" /> : <Trash2 className="size-4" />}
              </IconButton>
              <IconButton label="Put in a new folder" disabled={!selected} onClick={() => selected && void newFolder(selected.id)}><FolderPlus className="size-4" /></IconButton>
              <span className="flex-1" />
              <IconButton label="Move source up" disabled={!canStep(-1)} onClick={() => chosen && void arrange(step(order, chosen, -1))}><ArrowUp className="size-4" /></IconButton>
              <IconButton label="Move source down" disabled={!canStep(1)} onClick={() => chosen && void arrange(step(order, chosen, 1))}><ArrowDown className="size-4" /></IconButton>
            </>
          }
        >
          {items.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center gap-2 p-2 text-center text-xs text-muted">
              <p>This scene is empty. Add something, or drop files from your computer here.</p>
              <Button size="sm" variant="primary" icon={<Plus className="size-3.5" />} onClick={() => setAdding(true)}>Add the first source</Button>
            </div>
          ) : (
            <LayerList
              items={items}
              order={order}
              icons={KIND_META}
              picked={chosen}
              renaming={renaming}
              onPick={setPicked}
              onMenu={openMenu}
              onRenaming={setRenaming}
              onArrange={(next) => void arrange(next)}
              onItem={(id, patch) => void run(() => backend.updateSceneItem(id, patch))}
              onRenameFolder={(from, to) => void nameFolder(from, to)}
              onFolder={(name, patch) => void run(() => backend.updateLayerFolder(active.id, name, patch))}
            />
          )}
        </Dock>
        <MixerDock items={live?.items ?? []} onChange={(id, audio) => void run(() => backend.updateSceneItem(id, { audio }))} />
        <TransitionDock />
        <ControlsDock studio={studio} onStudio={(on) => void run(() => backend.setStudioMode(on))} />
      </div>

      <Menu at={menu} onClose={closeMenu} />
      <AddSourceDialog open={adding} onClose={() => setAdding(false)} onAdd={add} />
      <Dialog
        open={removing !== null}
        title={`Remove “${removing?.name ?? ""}”?`}
        onClose={() => setRemoving(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setRemoving(null)}>Cancel</Button>
            <Button variant="danger" onClick={() => void removeIt()}>Remove</Button>
          </>
        }
      >
        <p>{removing?.what === "scene" ? "The scene goes, with every source in it." : "It goes out of this scene."} This can't be undone. Files on your computer stay where they are.</p>
      </Dialog>
      <Dialog
        open={nameDialog !== null}
        title={nameDialog?.kind === "rename" ? "Edit scene" : nameDialog?.kind === "duplicate" ? "Duplicate scene" : "New scene collection"}
        onClose={() => setNameDialog(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setNameDialog(null)}>Cancel</Button>
            <Button variant="primary" onClick={submitName}>Save</Button>
          </>
        }
      >
        <Field label="Name" htmlFor="nd-name" error={dialogError}>
          <TextInput
            id="nd-name"
            value={nameDialog?.value ?? ""}
            maxLength={64}
            onChange={(e) => nameDialog && setNameDialog({ ...nameDialog, value: e.target.value })}
            onKeyDown={(e) => e.key === "Enter" && submitName()}
          />
        </Field>
        {nameDialog?.kind === "rename" && (
          <Field label="Folder (optional)" htmlFor="nd-folder" hint="Scenes with the same folder are grouped together.">
            <TextInput
              id="nd-folder"
              value={nameDialog.folder}
              maxLength={64}
              onChange={(e) => setNameDialog({ ...nameDialog, folder: e.target.value })}
              onKeyDown={(e) => e.key === "Enter" && submitName()}
            />
          </Field>
        )}
      </Dialog>
    </div>
  );
}
