// Pure helpers for the layer list: folders, and moving layers around.
// Lists here run from the top layer to the bottom one, like on screen; the
// backend stores them the other way round.

import type { PlacedLayer, SceneItem } from "../../lib/types";

export interface Block {
  /** null: one layer that isn't in a folder. */
  folder: string | null;
  ids: string[];
}

/** What is dragged or chosen: one layer, or a folder with everything in it. */
export type Picked = { layer: string } | { folder: string };

/** Where something is dropped. */
export type Spot =
  | { at: "before" | "after"; layer: string }
  | { at: "before" | "into"; folder: string }
  | { at: "end" };

export const topFirst = (items: SceneItem[]): PlacedLayer[] => items.map(({ id, folder }) => ({ id, folder })).reverse();
export const bottomFirst = (list: PlacedLayer[]): PlacedLayer[] => [...list].reverse();

/** Neighbours in the same folder form one block. */
export function blocks(list: PlacedLayer[]): Block[] {
  const out: Block[] = [];
  for (const { id, folder } of list) {
    const last = out.at(-1);
    if (folder !== null && last?.folder === folder) last.ids.push(id);
    else out.push({ folder, ids: [id] });
  }
  return out;
}

const flat = (bs: Block[]): PlacedLayer[] => bs.flatMap((b) => b.ids.map((id) => ({ id, folder: b.folder })));

/**
 * One step up (-1) or down (1). A layer first goes into a folder it meets, and
 * out of its own folder at the folder's edge.
 */
export function step(list: PlacedLayer[], picked: Picked, dir: -1 | 1): PlacedLayer[] {
  if ("folder" in picked) {
    const bs = blocks(list);
    const i = bs.findIndex((b) => b.folder === picked.folder);
    const j = i + dir;
    if (i < 0 || j < 0 || j >= bs.length) return list;
    [bs[i], bs[j]] = [bs[j], bs[i]];
    return flat(bs);
  }
  const i = list.findIndex((l) => l.id === picked.layer);
  if (i < 0) return list;
  const [me, next] = [list[i], list[i + dir] as PlacedLayer | undefined];
  const moved = [...list];
  if (me.folder !== null && next?.folder !== me.folder) moved[i] = { ...me, folder: null };
  else if (!next) return list;
  else if (me.folder === null && next.folder !== null) moved[i] = { ...me, folder: next.folder };
  else [moved[i], moved[i + dir]] = [next, me];
  return moved;
}

/** Puts what was dragged where it was dropped. */
export function drop(list: PlacedLayer[], picked: Picked, spot: Spot): PlacedLayer[] {
  if ("folder" in picked) {
    const bs = blocks(list);
    const mine = bs.find((b) => b.folder === picked.folder);
    const rest = bs.filter((b) => b !== mine);
    if (!mine) return list;
    if (spot.at === "end") return flat([...rest, mine]);
    const at = rest.findIndex((b) => ("folder" in spot ? b.folder === spot.folder : b.ids.includes(spot.layer)));
    if (at < 0) return list;
    // A folder can't go into another one: it lands beside it.
    rest.splice(at + (spot.at === "after" ? 1 : 0), 0, mine);
    return flat(rest);
  }
  const me = list.find((l) => l.id === picked.layer);
  const rest = list.filter((l) => l.id !== picked.layer);
  if (!me) return list;
  if (spot.at === "end") return [...rest, { ...me, folder: null }];
  const at = rest.findIndex((l) => ("folder" in spot ? l.folder === spot.folder : l.id === spot.layer));
  if (at < 0) return list;
  const folder = "folder" in spot ? (spot.at === "into" ? spot.folder : null) : rest[at].folder;
  rest.splice(at + (spot.at === "after" ? 1 : 0), 0, { ...me, folder });
  return rest;
}

/** "Folder", "Folder 2"… whichever is free. */
export function freeFolderName(list: PlacedLayer[]): string {
  for (let n = 1; ; n++) {
    const name = n === 1 ? "Folder" : `Folder ${n}`;
    if (!list.some((l) => l.folder === name)) return name;
  }
}

/** Puts a layer in a new folder, where the layer (or the folder it was in) is. */
export function intoNewFolder(list: PlacedLayer[], id: string, name: string): PlacedLayer[] {
  const from = list.find((l) => l.id === id)?.folder ?? null;
  const out = from === null ? list : drop(list, { layer: id }, { at: "before", folder: from });
  return out.map((l) => (l.id === id ? { ...l, folder: name } : l));
}

export const renameFolder = (list: PlacedLayer[], from: string, to: string | null): PlacedLayer[] =>
  list.map((l) => (l.folder === from ? { ...l, folder: to } : l));

export const sameOrder = (a: PlacedLayer[], b: PlacedLayer[]) => JSON.stringify(a) === JSON.stringify(b);
