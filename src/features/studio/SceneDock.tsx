import { ArrowDown, ArrowUp, Copy, Folder, Pencil, Plus, Trash2 } from "lucide-react";
import type { MouseEvent } from "react";
import { cx } from "../../components/ui";
import type { MenuItem } from "../../components/ui/Menu";
import type { Scene } from "../../lib/types";
import { Dock, IconButton } from "./Dock";

/** Scenes without a folder first, then one group per folder (first-seen order). */
function groupByFolder(scenes: Scene[]) {
  const groups = new Map<string, { scene: Scene; index: number }[]>();
  scenes.forEach((scene, index) => {
    const key = scene.folder ?? "";
    if (!groups.has(key)) groups.set(key, []);
    groups.get(key)!.push({ scene, index });
  });
  const entries = [...groups.entries()];
  entries.sort(([a], [b]) => (a === "" ? -1 : b === "" ? 1 : 0));
  return entries;
}

/** The scenes. One click shows a scene (in Studio mode: prepares it). */
export function SceneDock({ scenes, editingId, liveId, sending, onOpen, onAdd, onMove, onRename, onDuplicate, onRemove, onMenu }: {
  scenes: Scene[];
  editingId: string;
  /** Marked as on air; only in Studio mode, where you can work on another one. */
  liveId: string | null;
  /** Something is streamed or recorded right now. */
  sending: boolean;
  onOpen: (id: string) => void;
  onAdd: () => void;
  /** Moves the open scene. */
  onMove: (dir: -1 | 1) => void;
  onRename: (s: Scene) => void;
  onDuplicate: (s: Scene) => void;
  onRemove: (s: Scene) => void;
  onMenu: (items: MenuItem[], label: string, e: MouseEvent) => void;
}) {
  const at = scenes.findIndex((s) => s.id === editingId);
  const open = scenes[at];
  const only = scenes.length <= 1;
  const menu = (s: Scene): MenuItem[] => [
    { label: "Rename or put in a folder", icon: <Pencil className="size-3.5" />, onClick: () => onRename(s) },
    { label: "Duplicate", icon: <Copy className="size-3.5" />, onClick: () => onDuplicate(s) },
    "line",
    { label: "Delete…", icon: <Trash2 className="size-3.5" />, danger: true, disabled: only, onClick: () => onRemove(s) },
  ];
  return (
    <Dock
      title="Scenes"
      tools={
        <>
          <IconButton label="Add scene" strong onClick={onAdd}><Plus className="size-4" /></IconButton>
          <IconButton label="Delete scene" disabled={only || !open} onClick={() => onRemove(open)}><Trash2 className="size-4" /></IconButton>
          <IconButton label="Rename scene" disabled={!open} onClick={() => onRename(open)}><Pencil className="size-4" /></IconButton>
          <span className="flex-1" />
          <IconButton label="Move scene up" disabled={at <= 0} onClick={() => onMove(-1)}><ArrowUp className="size-4" /></IconButton>
          <IconButton label="Move scene down" disabled={at < 0 || at === scenes.length - 1} onClick={() => onMove(1)}><ArrowDown className="size-4" /></IconButton>
        </>
      }
    >
      <ul aria-label="Scenes" className="space-y-0.5">
        {groupByFolder(scenes).flatMap(([folder, group]) => [
          folder && (
            <li key={`f-${folder}`} aria-label={`Folder ${folder}`} className="flex items-center gap-1.5 px-2 pt-1.5 pb-0.5 text-[11px] font-medium tracking-wide text-faint uppercase">
              <Folder className="size-3" aria-hidden /> {folder}
            </li>
          ),
          ...group.map(({ scene: s }) => {
            const isOpen = s.id === editingId;
            return (
              <li key={s.id} className={folder ? "pl-3" : undefined}>
                <button
                  type="button"
                  aria-current={isOpen ? "true" : undefined}
                  title={s.name}
                  onClick={() => !isOpen && onOpen(s.id)}
                  onDoubleClick={() => onRename(s)}
                  onContextMenu={(e) => {
                    e.preventDefault();
                    onMenu(menu(s), s.name, e);
                  }}
                  className={cx("flex h-8 w-full items-center gap-1 rounded-md px-2.5 text-left text-sm", isOpen ? "bg-accent-soft text-fg outline outline-1 -outline-offset-1 outline-accent" : "text-muted hover:bg-panel-2 hover:text-fg")}
                >
                  <span className="min-w-0 flex-1 truncate">{s.name}</span>
                  {s.id === liveId && <span className={cx("rounded px-1 text-[10px] font-medium", sending ? "bg-danger/15 text-danger" : "bg-panel-3 text-muted")} aria-label="On air" title="What viewers and recordings get">{sending ? "LIVE" : "ON"}</span>}
                </button>
              </li>
            );
          }),
        ])}
      </ul>
    </Dock>
  );
}
