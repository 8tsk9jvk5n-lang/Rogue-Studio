import { ChevronDown, ChevronRight, Eye, EyeOff, Folder, Lock, LockOpen, TriangleAlert } from "lucide-react";
import { useEffect, useRef, useState, type ComponentType, type MouseEvent, type PointerEvent as ReactPointerEvent, type ReactNode } from "react";
import { cx } from "../../components/ui";
import type { PlacedLayer, SceneItem, SourceKind } from "../../lib/types";
import { blocks, drop, sameOrder, type Picked, type Spot } from "./layers";

/** How far the mouse goes before a press becomes a drag. */
const DRAG_PX = 5;

const isPicked = (p: Picked | null, row: Picked) =>
  p !== null && ("layer" in row ? "layer" in p && p.layer === row.layer : "folder" in p && p.folder === row.folder);

/** The row under the mouse, and which part of it. */
function spotAt(list: HTMLElement, x: number, y: number): Spot | null {
  const box = list.getBoundingClientRect();
  if (x < box.left || x > box.right || y < box.top - 20 || y > box.bottom + 60) return null;
  const rows = [...list.querySelectorAll<HTMLElement>("[data-layer],[data-folder]")];
  for (const row of rows) {
    const r = row.getBoundingClientRect();
    if (y > r.bottom) continue;
    const part = (y - r.top) / r.height;
    if (row.dataset.folder !== undefined) return { at: part < 0.3 ? "before" : "into", folder: row.dataset.folder };
    return { at: part < 0.5 ? "before" : "after", layer: row.dataset.layer! };
  }
  return { at: "end" };
}

interface RowProps {
  row: Picked;
  name: string;
  icon: ComponentType<{ className?: string }>;
  picked: boolean;
  visible: boolean;
  locked: boolean;
  inFolder?: boolean;
  missing?: boolean;
  fold?: ReactNode;
  marker: "before" | "after" | "into" | null;
  onPress: (e: ReactPointerEvent) => void;
  onPick: () => void;
  onMenu: (e: MouseEvent) => void;
  renaming: boolean;
  onRenaming: (on: boolean) => void;
  onRename: (name: string) => void;
  onVisible: () => void;
  onLocked: () => void;
}

function Row({ row, name, icon: Icon, picked, visible, locked, inFolder, missing, fold, marker, onPress, onPick, onMenu, renaming, onRenaming, onRename, onVisible, onLocked }: RowProps) {
  const [draft, setText] = useState<string | null>(null);
  const setDraft = (v: string | null) => {
    setText(v);
    if (v === null) onRenaming(false);
  };
  useEffect(() => {
    if (renaming) setText(name);
  }, [renaming, name]);
  const what = "folder" in row ? `folder ${name}` : name;
  const finish = (save: boolean) => {
    if (save && draft?.trim() && draft.trim() !== name) onRename(draft.trim());
    setDraft(null);
  };
  // What's switched off or locked always shows its icon; the rest on hover.
  const quiet = "opacity-0 group-hover:opacity-100 focus-visible:opacity-100";
  const button = "rounded p-1 text-muted hover:bg-panel-3 hover:text-fg";
  return (
    <li
      aria-label={"folder" in row ? `Folder ${name}` : undefined}
      aria-selected={picked}
      data-layer={"layer" in row ? row.layer : undefined}
      data-folder={"folder" in row ? row.folder : undefined}
      onPointerDown={(e) => draft === null && onPress(e)}
      onClick={onPick}
      onDoubleClick={() => setDraft(name)}
      onContextMenu={onMenu}
      className={cx(
        "group relative flex h-8 cursor-pointer items-center gap-1.5 rounded-md pr-1.5 text-sm",
        inFolder ? "pl-8" : fold ? "pl-1" : "pl-2.5",
        picked ? "bg-accent-soft text-fg outline outline-1 -outline-offset-1 outline-accent" : "hover:bg-panel-2",
        !visible && "text-faint",
        marker === "into" && "bg-accent-soft",
      )}
    >
      {(marker === "before" || marker === "after") && (
        <span aria-hidden className={cx("pointer-events-none absolute inset-x-0 h-0.5 bg-accent-bright", marker === "before" ? "-top-px" : "-bottom-px")} />
      )}
      {fold}
      <Icon className="size-4 shrink-0 text-muted" aria-hidden />
      {draft === null ? (
        <button
          type="button"
          title={name}
          className="min-w-0 flex-1 truncate text-left"
          onKeyDown={(e) => {
            if (e.key !== "F2") return;
            e.preventDefault();
            setDraft(name);
          }}
        >
          {name}
        </button>
      ) : (
        <input
          autoFocus
          aria-label={`New name for ${what}`}
          value={draft}
          maxLength={64}
          onFocus={(e) => e.currentTarget.select()}
          onChange={(e) => setDraft(e.target.value)}
          onBlur={() => finish(true)}
          onKeyDown={(e) => {
            if (e.key === "Enter") finish(true);
            if (e.key === "Escape") finish(false);
          }}
          className="h-6 min-w-0 flex-1 rounded border border-accent bg-bg px-1.5 text-sm text-fg outline-none"
        />
      )}
      {missing && (
        <span role="img" aria-label="The file is gone" title="The file is gone: it was moved, renamed or deleted. Choose it again in the properties." className="shrink-0 text-warning">
          <TriangleAlert className="size-3.5" aria-hidden />
        </span>
      )}
      <button type="button" aria-label={`${locked ? "Unlock" : "Lock"} ${what}`} title={locked ? "Unlock" : "Lock"} className={cx(button, !locked && quiet)} onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()} onClick={(e) => { e.stopPropagation(); onLocked(); }}>
        {locked ? <Lock className="size-3.5" /> : <LockOpen className="size-3.5" />}
      </button>
      <button type="button" aria-label={`${visible ? "Hide" : "Show"} ${what}`} title={visible ? "Hide" : "Show"} className={cx(button, visible && quiet)} onPointerDown={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()} onClick={(e) => { e.stopPropagation(); onVisible(); }}>
        {visible ? <Eye className="size-3.5" /> : <EyeOff className="size-3.5" />}
      </button>
    </li>
  );
}

/** The layers of a scene, top layer first, with folders. Drag to move them. */
export function LayerList({ items, order, icons, missing, picked, renaming, onPick, onMenu, onRenaming, onArrange, onItem, onRenameFolder, onFolder }: {
  items: SceneItem[];
  /** Top first. */
  order: PlacedLayer[];
  icons: Record<SourceKind, { icon: ComponentType<{ className?: string }> }>;
  /** Layers whose file is gone. */
  missing: string[];
  picked: Picked | null;
  /** The row whose name is being changed, when that was asked for from a menu. */
  renaming: Picked | null;
  onPick: (p: Picked) => void;
  /** The right mouse button. */
  onMenu: (p: Picked, e: MouseEvent) => void;
  onRenaming: (p: Picked | null) => void;
  onArrange: (order: PlacedLayer[]) => void;
  onItem: (id: string, patch: { name?: string; visible?: boolean; locked?: boolean }) => void;
  onRenameFolder: (from: string, to: string) => void;
  onFolder: (folder: string, patch: { visible?: boolean; locked?: boolean }) => void;
}) {
  const list = useRef<HTMLUListElement>(null);
  const [closed, setClosed] = useState<string[]>([]);
  const [target, setTarget] = useState<Spot | null>(null);
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);

  // The webview's own drag and drop doesn't work in the app on Windows, so
  // this follows the mouse itself.
  function press(e: ReactPointerEvent, what: Picked) {
    if (e.button !== 0) return;
    const [x, y] = [e.clientX, e.clientY];
    let dragging = false;
    let spot: Spot | null = null;
    const move = (ev: PointerEvent) => {
      if (!dragging && Math.hypot(ev.clientX - x, ev.clientY - y) < DRAG_PX) return;
      dragging = true;
      document.body.style.cursor = "grabbing";
      spot = list.current && spotAt(list.current, ev.clientX, ev.clientY);
      setTarget(spot);
    };
    const key = (ev: KeyboardEvent) => ev.key === "Escape" && end();
    const up = () => {
      const [dropped, at] = [dragging, spot];
      end();
      if (!dropped) return;
      onPick(what);
      const next = at ? drop(order, what, at) : order;
      if (!sameOrder(next, order)) onArrange(next);
    };
    const end = () => {
      stop.current = null;
      setTarget(null);
      document.body.style.cursor = "";
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", up);
      window.removeEventListener("pointercancel", end);
      window.removeEventListener("keydown", key);
    };
    stop.current = end;
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", up);
    window.addEventListener("pointercancel", end);
    window.addEventListener("keydown", key);
  }

  const markerOf = (row: Picked) => {
    if (!target || target.at === "end") return null;
    if ("layer" in row) return "layer" in target && target.layer === row.layer ? target.at : null;
    return "folder" in target && target.folder === row.folder ? target.at : null;
  };

  const layer = (id: string, inFolder: boolean) => {
    const it = items.find((i) => i.id === id);
    if (!it) return null;
    const row = { layer: id };
    return (
      <Row
        key={id}
        row={row}
        name={it.name}
        icon={icons[it.source.kind].icon}
        picked={isPicked(picked, row)}
        visible={it.visible}
        locked={it.locked}
        inFolder={inFolder}
        missing={missing.includes(id)}
        marker={markerOf(row)}
        onPress={(e) => press(e, row)}
        onPick={() => onPick(row)}
        onMenu={(e) => onMenu(row, e)}
        renaming={isPicked(renaming, row)}
        onRenaming={() => onRenaming(null)}
        onRename={(name) => onItem(id, { name })}
        onVisible={() => onItem(id, { visible: !it.visible })}
        onLocked={() => onItem(id, { locked: !it.locked })}
      />
    );
  };

  return (
    <ul ref={list} aria-label="Layers" className="relative space-y-0.5">
      {blocks(order).flatMap((b) => {
        const { folder } = b;
        if (folder === null) return [layer(b.ids[0], false)];
        const inside = items.filter((i) => b.ids.includes(i.id));
        const visible = inside.some((i) => i.visible);
        const locked = inside.every((i) => i.locked);
        const open = !closed.includes(folder);
        const row = { folder };
        return [
          <Row
            key={`folder-${folder}`}
            row={row}
            name={folder}
            icon={Folder}
            picked={isPicked(picked, row)}
            visible={visible}
            locked={locked}
            marker={markerOf(row)}
            fold={
              <button
                type="button"
                aria-label={`${open ? "Close" : "Open"} folder ${folder}`}
                aria-expanded={open}
                className="rounded p-0.5 text-muted hover:text-fg"
                onPointerDown={(e) => e.stopPropagation()}
                onDoubleClick={(e) => e.stopPropagation()}
                onClick={(e) => {
                  e.stopPropagation();
                  setClosed((c) => (open ? [...c, folder] : c.filter((f) => f !== folder)));
                }}
              >
                {open ? <ChevronDown className="size-3.5" /> : <ChevronRight className="size-3.5" />}
              </button>
            }
            onPress={(e) => press(e, row)}
            onPick={() => onPick(row)}
            onMenu={(e) => onMenu(row, e)}
            renaming={isPicked(renaming, row)}
            onRenaming={() => onRenaming(null)}
            onRename={(name) => onRenameFolder(folder, name)}
            onVisible={() => onFolder(folder, { visible: !visible })}
            onLocked={() => onFolder(folder, { locked: !locked })}
          />,
          ...(open ? b.ids.map((id) => layer(id, true)) : []),
        ];
      })}
      {target?.at === "end" && <li aria-hidden className="h-0.5 bg-accent-bright" />}
    </ul>
  );
}
