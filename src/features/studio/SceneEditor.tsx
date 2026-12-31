import { MessageSquare,
  ArrowDown,
  ArrowDownToLine,
  ArrowUp,
  ArrowUpToLine,
  ClipboardPaste,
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
  Redo2,
  Scan,
  Trash2,
  Undo2,
  Upload,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState, type MouseEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Dialog, Field, Notice, Select, Spinner, TextInput } from "../../components/ui";
import { Menu, type MenuAt, type MenuItem } from "../../components/ui/Menu";
import { toBackendError } from "../../lib/backend";
import type { PlacedLayer, SceneItem, ScenesState, SourceSpec, Transform } from "../../lib/types";
import { keyOf } from "../audio/AddSoundMenu";
import { useGoLive } from "../live/goLive";
import { useRecording } from "../recordings/useRecording";
import { AddSourceDialog } from "./AddSourceDialog";
import { ChatPanel } from "./ChatPanel";
import { ControlsDock } from "./ControlsDock";
import { Dock, IconButton } from "./Dock";
import { fileName, fileTitle } from "./FileField";
import { sourceForFile } from "./files";
import { centred, originalSize } from "./geometry";
import { copyName, freeName, itemsOf, NO_HISTORY, record, travel, type History } from "./history";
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
import { useShortcuts } from "../../lib/useShortcuts";

type NameDialog =
  | { kind: "rename"; sceneId: string; value: string; folder: string }
  | { kind: "duplicate"; sceneId: string; value: string }
  | { kind: "collection"; value: string }
  | null;

/** Shortest time between two places sent while dragging: the preview shows about 10 pictures a second. */
const PLACE_MS = 80;
/** Named after their file. */
const WITH_FILE = new Set(["image", "mediaFile"]);
const DEVICES = new Set(["microphone", "desktopAudio"]);
/** A new picture needs a moment before its size is known. */
const SIZE_TRIES = 15;
const SIZE_MS = 100;

const CHAT_OPEN = "studio-chat-open";
function chatWasOpen(): boolean {
  try {
    return localStorage.getItem(CHAT_OPEN) === "1";
  } catch {
    return false;
  }
}
function rememberChat(open: boolean) {
  try {
    localStorage.setItem(CHAT_OPEN, open ? "1" : "0");
  } catch {
    // Then it's closed next time.
  }
}

export function SceneEditor() {
  const { backend, isPro, engine, info } = useReadyApp();
  const { onAir } = useGoLive();
  const { recording } = useRecording();
  const [st, setSt] = useState<ScenesState | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [picked, setPicked] = useState<Picked | null>(null);
  const [renaming, setRenaming] = useState<Picked | null>(null);
  const [adding, setAdding] = useState(false);
  const [menu, setMenu] = useState<MenuAt | null>(null);
  const closeMenu = useCallback(() => setMenu(null), []);
  const [removing, setRemoving] = useState<{ id: string; name: string } | null>(null);
  const [removed, setRemoved] = useState<string | null>(null);
  /** A channel of the mixer whose properties are open, and the one just removed. */
  const [channelId, setChannelId] = useState<string | null>(null);
  const [removedChannel, setRemovedChannel] = useState<SceneItem | null>(null);
  const [copied, setCopied] = useState<SceneItem | null>(null);
  const [histories, setHistories] = useState<Record<string, History>>({});
  const [details, setDetails] = useState(true);
  const [chat, setChat] = useState(chatWasOpen);
  const [dropping, setDropping] = useState(false);
  const [nameDialog, setNameDialog] = useState<NameDialog>(null);
  const [dialogError, setDialogError] = useState<string | null>(null);
  const [notice, setNotice] = useState<string | null>(null);

  // The newest state, for what's still under way when it changes.
  const now = useRef<ScenesState | null>(null);
  const show = useCallback((next: ScenesState) => {
    now.current = next;
    setSt(next);
  }, []);
  /** Shows a change made here, and remembers it for undo. */
  const commit = useCallback(
    (next: ScenesState, how?: { open?: boolean; join?: boolean }) => {
      const was = now.current;
      show(next);
      const at = Date.now();
      setHistories((all) => {
        const out = { ...all };
        for (const { id, items } of next.collection.scenes) {
          const before = itemsOf(was, id);
          if (before) out[id] = record(all[id] ?? NO_HISTORY, before, items, at, how);
        }
        return out;
      });
    },
    [show],
  );

  useEffect(() => {
    backend.getScenes().then(show).catch((e) => setError(toBackendError(e).message));
    // Automation can switch scenes or change sources; show it.
    return backend.onScenesChanged(() => {
      backend.getScenes().then(show).catch(() => {});
    });
  }, [backend, show]);

  const run = useCallback(
    async (fn: () => Promise<ScenesState>, how?: { open?: boolean }) => {
      setError(null);
      setRemoved(null);
      setRemovedChannel(null);
      try {
        commit(await fn(), how);
        return true;
      } catch (e) {
        setError(toBackendError(e).message);
        return false;
      }
    },
    [commit],
  );

  const layout = useSceneLayout(st);
  const editing = st ? (st.studioSceneId ?? st.activeSceneId) : null;

  const add = useCallback(
    async (spec: SourceSpec, name?: string) => {
      if (!editing) return;
      setRemoved(null);
      setNotice(null);
      const there = itemsOf(now.current, editing) ?? [];
      const label = KIND_META[spec.kind].label;
      const channel = now.current?.mixer.find((c) => keyOf(c.source) === keyOf(spec));
      const next = await backend.addSceneItem(editing, spec, name ?? (WITH_FILE.has(spec.kind) ? undefined : freeName(label, there.map((i) => i.name))));
      if (channel) setNotice(`“${channel.name}” in the mixer has this sound already, for every scene. You hear it once.`);
      else if (DEVICES.has(spec.kind) && there.some((i) => JSON.stringify(i.source) === JSON.stringify(spec)))
        setNotice(`${label} was in this scene already, so you now hear it twice as loud. Remove one of them.`);
      commit(next);
      const added = itemsOf(next, editing)?.at(-1);
      if (!added) return;
      setPicked({ layer: added.id });
      // A logo keeps its own size; blown up to the whole screen it's only in the way.
      if (spec.kind !== "image" || engine.state !== "ready") return;
      for (let i = 0; i < SIZE_TRIES; i++) {
        const canvas = await backend.getSceneLayout(editing).catch(() => null);
        const size = canvas?.layers.find((l) => l.id === added.id);
        if (canvas && size && size.width > 0 && size.height > 0) {
          const untouched = itemsOf(now.current, editing)?.find((it) => it.id === added.id)?.transform.fit;
          if (untouched && size.width < canvas.width && size.height < canvas.height)
            commit(await backend.updateSceneItem(added.id, { transform: originalSize(added.transform, size, canvas) }), { join: true });
          return;
        }
        await new Promise((r) => setTimeout(r, SIZE_MS));
      }
    },
    [backend, editing, commit, engine.state],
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
  const waiting = useRef<{ id: string; transform: Transform; done: boolean } | null>(null);
  const sending = useRef<Promise<void> | null>(null);
  const place = useCallback(
    (id: string, transform: Transform, done: boolean) => {
      waiting.current = { id, transform, done };
      sending.current ??= (async () => {
        while (waiting.current) {
          const next = waiting.current;
          waiting.current = null;
          if (!(await run(() => backend.updateSceneItem(next.id, { transform: next.transform }), { open: !next.done }))) break;
          if (waiting.current) await new Promise((r) => setTimeout(r, PLACE_MS));
        }
        waiting.current = null;
        sending.current = null;
      })();
      return done ? sending.current : Promise.resolve();
    },
    [backend, run],
  );

  const history = (editing && histories[editing]) || NO_HISTORY;
  async function go(way: "undo" | "redo") {
    const items = itemsOf(now.current, editing);
    if (!editing || !items || !history[way].length) return;
    setError(null);
    setRemoved(null);
    const to = travel(history, items, way);
    if (!to) {
      setHistories((all) => ({ ...all, [editing]: NO_HISTORY }));
      return setError("This scene was changed by something else in the meantime, so earlier steps can't be undone.");
    }
    try {
      show(await backend.restoreSceneItems(editing, to.items));
      setHistories((all) => ({ ...all, [editing]: to.history }));
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }
  const chosenItem = picked && "layer" in picked ? itemsOf(st, editing)?.find((i) => i.id === picked.layer) : undefined;
  useShortcuts({
    "ctrl+z": () => void go("undo"),
    "ctrl+shift+z": () => void go("redo"),
    "ctrl+y": () => void go("redo"),
    // Text that's selected on the page is copied as always.
    "ctrl+c": chosenItem && !window.getSelection()?.toString() ? () => setCopied(chosenItem) : undefined,
    "ctrl+v": copied ? () => void putCopy(copied) : undefined,
    "ctrl+d": chosenItem && (() => void putCopy(chosenItem)),
    delete: picked ? () => void removeChosen() : undefined,
    backspace: picked ? () => void removeChosen() : undefined,
    f2: picked ? () => setRenaming(picked) : undefined,
  });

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
  const channel = (!picked && st.mixer.find((c) => c.id === channelId)) || null;
  const folder = picked && "folder" in picked && order.some((l) => l.folder === picked.folder) ? picked.folder : null;
  const chosen = selected || folder !== null ? picked : null;

  function moveScene(dir: -1 | 1) {
    const ids = scenes.map((s) => s.id);
    const j = activeIdx + dir;
    [ids[activeIdx], ids[j]] = [ids[j], ids[activeIdx]];
    void run(() => backend.reorderScenes(ids));
  }

  /** A new scene opens at once, so the next source goes there; never on air, where viewers would see it empty. */
  async function addScene() {
    setNotice(null);
    if (!(await run(() => backend.createScene()))) return;
    const made = now.current?.collection.scenes.at(-1);
    if (!made) return;
    if (studio) return void run(() => backend.setStudioScene(made.id));
    if (onAir || recording) return setNotice(`“${made.name}” is ready. Viewers see it as soon as you open it; with Studio mode you can fill it first.`);
    void run(() => backend.setActiveScene(made.id));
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

  /** At once, without asking: it can be undone. A folder keeps what's in it. */
  async function removeSource(it: SceneItem) {
    if (!(await run(() => backend.removeSceneItem(it.id)))) return;
    setPicked(null);
    setRemoved(it.name);
  }
  async function removeChosen() {
    if (selected) return removeSource(selected);
    if (folder !== null && (await arrange(renameFolder(order, folder, null)))) setPicked(null);
  }

  /** With its volume and filters. */
  async function putChannelBack(c: SceneItem) {
    await run(async () => {
      const made = await backend.addMixerChannels([{ source: c.source, name: c.name }]);
      const back = made.mixer.find((x) => JSON.stringify(x.source) === JSON.stringify(c.source));
      return back ? backend.updateSceneItem(back.id, { audio: c.audio, filters: c.filters }) : made;
    });
  }

  /** Puts a copy in the open scene; it may come from another one. */
  async function putCopy(it: SceneItem) {
    setError(null);
    setRemoved(null);
    try {
      const made = await backend.addSceneItem(active.id, it.source, copyName(it.name, items.map((i) => i.name)));
      const id = itemsOf(made, active.id)!.at(-1)!.id;
      commit(await backend.updateSceneItem(id, { transform: it.transform, audio: it.audio, filters: it.filters, visible: it.visible }));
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
    const ctrl = info.os === "macos" ? "⌘" : "Ctrl+";
    return [
      { label: "Rename", icon: <Pencil className="size-3.5" />, hint: "F2", onClick: () => setRenaming(me) },
      { label: "Copy", icon: <Copy className="size-3.5" />, hint: `${ctrl}C`, onClick: () => setCopied(it) },
      { label: "Paste", icon: <ClipboardPaste className="size-3.5" />, hint: `${ctrl}V`, disabled: !copied, onClick: () => copied && void putCopy(copied) },
      { label: "Duplicate", icon: <Copy className="size-3.5" />, hint: `${ctrl}D`, onClick: () => void putCopy(it) },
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
      { label: "Remove", icon: <Trash2 className="size-3.5" />, hint: info.os === "macos" ? "⌫" : "Del", danger: true, onClick: () => void removeSource(it) },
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
      commit(next);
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
        {removed && (
          <p role="status" className="flex min-w-0 items-center gap-2 text-xs text-muted">
            <span className="truncate">Removed “{removed}”.</span>
            <Button size="sm" onClick={() => void go("undo")}>Put it back</Button>
          </p>
        )}
        {removedChannel && (
          <p role="status" className="flex min-w-0 items-center gap-2 text-xs text-muted">
            <span className="truncate">Removed “{removedChannel.name}” from the mixer.</span>
            <Button size="sm" onClick={() => void putChannelBack(removedChannel)}>Put it back</Button>
          </p>
        )}
        <span className="flex-1" />
        <div className="flex items-center gap-0.5">
          <IconButton label="Undo" disabled={!history.undo.length} onClick={() => void go("undo")}><Undo2 className="size-4" /></IconButton>
          <IconButton label="Redo" disabled={!history.redo.length} onClick={() => void go("redo")}><Redo2 className="size-4" /></IconButton>
        </div>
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
                    commit(next);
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
        <Button
          size="sm"
          variant="ghost"
          aria-pressed={chat}
          icon={<MessageSquare className="size-3.5" />}
          onClick={() => {
            setChat(!chat);
            rememberChat(!chat);
          }}
        >
          {chat ? "Hide chat" : "Show chat"}
        </Button>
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
        {(details || chat) && (
          <div className="flex w-72 shrink-0 flex-col gap-2">
            {chat && <ChatPanel className="flex-1" />}
            {/* With nothing chosen, the chat has the room for itself. */}
            {details && (!chat || selected || channel) && (
          <section aria-label="Properties" className="flex min-h-0 flex-1 flex-col rounded-lg border border-line bg-panel">
            <h2 className="shrink-0 truncate border-b border-line px-3 py-2 text-xs font-semibold">{selected ?? channel ? `Properties of “${(selected ?? channel)!.name}”` : "Properties"}</h2>
            <div className="min-h-0 flex-1 overflow-y-auto p-3">
              {selected ? <PropertiesPanel item={selected} missing={layout?.missing.includes(selected.id) ?? false} run={run} /> : channel ? <PropertiesPanel item={channel} missing={false} run={run} /> : <p className="text-sm text-muted">Choose a source, in the list or in the preview, to change it here.</p>}
            </div>
          </section>
            )}
          </div>
        )}
      </div>

      <div className="grid h-60 shrink-0 grid-cols-[minmax(10.5rem,1fr)_minmax(11rem,1.35fr)_minmax(9rem,1.5fr)_minmax(7.5rem,0.9fr)_minmax(10rem,0.95fr)] gap-2">
        <SceneDock
          scenes={scenes}
          editingId={editingId}
          liveId={studio ? st.activeSceneId : null}
          sending={onAir || recording}
          onOpen={(id) => void run(() => (studio ? backend.setStudioScene(id) : backend.setActiveScene(id)))}
          onAdd={() => void addScene()}
          onMove={moveScene}
          onRename={(s) => { setDialogError(null); setNameDialog({ kind: "rename", sceneId: s.id, value: s.name, folder: s.folder ?? "" }); }}
          onDuplicate={(s) => { setDialogError(null); setNameDialog({ kind: "duplicate", sceneId: s.id, value: `${s.name} copy` }); }}
          onRemove={(s) => setRemoving({ id: s.id, name: s.name })}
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
              missing={layout?.missing ?? []}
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
        <MixerDock
          items={live?.items ?? []}
          mixer={st.mixer}
          picked={channel?.id ?? null}
          onChange={(id, audio) => void run(() => backend.updateSceneItem(id, { audio }))}
          onAdded={commit}
          onPick={(id) => {
            setPicked(null);
            setChannelId(id);
            setDetails(true);
          }}
          onRemove={(c) => void run(() => backend.removeSceneItem(c.id)).then((ok) => ok && setRemovedChannel(c))}
          onError={setError}
        />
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
            <Button
              variant="danger"
              onClick={() => {
                const { id } = removing!;
                setRemoving(null);
                void run(() => backend.deleteScene(id));
              }}
            >
              Remove
            </Button>
          </>
        }
      >
        <p>The scene goes, with every source in it. This can't be undone. Files on your computer stay where they are.</p>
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
