// Undo and redo for the sources of a scene. Every step keeps the whole list
// before and after, so any kind of change can be taken back the same way.
import type { SceneItem, ScenesState } from "../../lib/types";

interface Step {
  before: SceneItem[];
  after: SceneItem[];
  /** What changed: more of the same soon after belongs to this step. */
  what: string;
  at: number;
  /** A drag that's still going on. */
  open: boolean;
}
export interface History {
  undo: Step[];
  redo: Step[];
}

const MAX_STEPS = 100;
/** Moving a slider or typing is one step, as long as there's no longer pause than this. */
const TOGETHER_MS = 800;

export const NO_HISTORY: History = { undo: [], redo: [] };
export const same = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

function whatChanged(before: SceneItem[], after: SceneItem[]): string {
  if (!same(before.map((i) => i.id), after.map((i) => i.id))) return "list";
  return after
    .flatMap((item, n) => (Object.keys(item) as (keyof SceneItem)[]).filter((k) => !same(item[k], before[n][k])).map((k) => `${item.id}.${k}`))
    .join();
}

/** `open`: this is part of a drag. `join`: this finishes the step before it. */
export function record(h: History, before: SceneItem[], after: SceneItem[], now: number, { open = false, join = false } = {}): History {
  if (same(before, after)) {
    // The end of a drag, at the place it already had.
    const last = h.undo.at(-1);
    return last?.open && !open ? { ...h, undo: [...h.undo.slice(0, -1), { ...last, open: false, at: 0 }] } : h;
  }
  const what = whatChanged(before, after);
  const last = h.undo.at(-1);
  const together = last && same(last.after, before) && (join || last.open || (last.what === what && what !== "list" && now - last.at < TOGETHER_MS));
  if (together) return { undo: [...h.undo.slice(0, -1), { ...last, after, at: last.open && !open ? 0 : now, open }], redo: [] };
  return { undo: [...h.undo, { before, after, what, at: now, open }].slice(-MAX_STEPS), redo: [] };
}

export const itemsOf = (st: ScenesState | null, sceneId: string | null) => st?.collection.scenes.find((s) => s.id === sceneId)?.items;

/**
 * The list to go back (or forward) to, and the history after that. null when
 * there's nothing, or something else (automation, a plugin) changed the scene
 * since: going back would throw that away.
 */
export function travel(h: History, now: SceneItem[], way: "undo" | "redo"): { items: SceneItem[]; history: History } | null {
  const step = h[way].at(-1);
  if (!step || !same(way === "undo" ? step.after : step.before, now)) return null;
  const closed = { ...step, open: false, at: 0 };
  return way === "undo"
    ? { items: step.before, history: { undo: h.undo.slice(0, -1), redo: [...h.redo, closed] } }
    : { items: step.after, history: { undo: [...h.undo, closed], redo: h.redo.slice(0, -1) } };
}

/** "Microphone" → "Microphone 2", whatever is free. */
export function freeName(name: string, taken: string[]): string {
  let n = 1;
  while (taken.includes(n === 1 ? name : `${name} ${n}`)) n++;
  return n === 1 ? name : `${name} ${n}`;
}

/** "Logo" → "Logo copy" → "Logo copy 2", whatever is free. */
export function copyName(name: string, taken: string[]): string {
  if (!taken.includes(name)) return name;
  const base = name.replace(/ copy( \d+)?$/, "").slice(0, 52);
  for (let n = 1; ; n++) {
    const next = n === 1 ? `${base} copy` : `${base} copy ${n}`;
    if (!taken.includes(next)) return next;
  }
}
