import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent as ReactPointerEvent } from "react";
import { cx } from "../../components/ui";
import { HANDLES, HANDLE_POS, type Guides, type Handle } from "../../lib/boxes";
import type { SceneItem, SceneLayout, Transform } from "../../lib/types";
import { boxOf, contains, isUpright, moved, resized } from "./geometry";

const SNAP_PX = 6;
const NO_GUIDES: Guides = { x: [], y: [] };

/**
 * Lies over the preview: click a layer to choose it, drag it to move it, drag
 * its handles to resize it. `onChange` is called while dragging (`done` false)
 * and once at the end.
 */
export function LayerFrame({ layout, items, picked, onPick, onMenu, onChange }: {
  layout: SceneLayout;
  /** Bottom to top. */
  items: SceneItem[];
  picked: string | null;
  onPick: (id: string | null) => void;
  /** The right mouse button, on a layer. */
  onMenu: (id: string, e: MouseEvent) => void;
  onChange: (id: string, t: Transform, done: boolean) => Promise<void>;
}) {
  const stage = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  // What's shown while dragging, before it's saved.
  const [draft, setDraft] = useState<{ id: string; transform: Transform } | null>(null);
  const [guides, setGuides] = useState(NO_GUIDES);
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);

  useLayoutEffect(() => {
    const el = stage.current;
    if (!el) return;
    const measure = () => setWidth(el.clientWidth);
    measure();
    if (typeof ResizeObserver === "undefined") return;
    const seen = new ResizeObserver(measure);
    seen.observe(el);
    return () => seen.disconnect();
  }, []);

  const scale = width / layout.width || 1;
  const item = items.find((i) => i.id === picked);
  const size = layout.layers.find((l) => l.id === picked);
  const shown = item && draft?.id === item.id ? draft.transform : item?.transform;

  async function save(id: string, transform: Transform) {
    await onChange(id, transform, true);
    setDraft((d) => (d?.transform === transform ? null : d));
  }

  function drag(e: ReactPointerEvent, it: SceneItem, handle: Handle | null) {
    const its = layout.layers.find((l) => l.id === it.id);
    if (!its || it.locked) return;
    const start = it.transform;
    const [x, y] = [e.clientX, e.clientY];
    let latest: Transform | null = null;
    const move = (ev: PointerEvent) => {
      const [dx, dy] = [(ev.clientX - x) / scale, (ev.clientY - y) / scale];
      if (!latest && Math.hypot(ev.clientX - x, ev.clientY - y) < 3) return;
      // Alt turns snapping off.
      const near = ev.altKey ? 0 : SNAP_PX / scale;
      const r = handle ? resized(start, its, layout, handle, dx, dy, near, ev.shiftKey) : moved(start, its, layout, dx, dy, near);
      latest = r.transform;
      setGuides(r.guides);
      setDraft({ id: it.id, transform: latest });
      void onChange(it.id, latest, false);
    };
    const end = () => {
      stop.current = null;
      setGuides(NO_GUIDES);
      window.removeEventListener("pointermove", move);
      window.removeEventListener("pointerup", end);
      window.removeEventListener("pointercancel", end);
      if (latest) void save(it.id, latest);
    };
    stop.current?.();
    stop.current = end;
    window.addEventListener("pointermove", move);
    window.addEventListener("pointerup", end);
    window.addEventListener("pointercancel", end);
  }

  /** The layer under the mouse. */
  function under(e: MouseEvent): SceneItem | undefined {
    if (!stage.current) return undefined;
    const r = stage.current.getBoundingClientRect();
    const point = { x: (e.clientX - r.left) / scale, y: (e.clientY - r.top) / scale };
    const hit = (i: SceneItem) => {
      const its = layout.layers.find((l) => l.id === i.id);
      return i.visible && !i.locked && its !== undefined && contains(i.transform, its, layout, point);
    };
    // The chosen layer first, so one that lies behind another can be moved too.
    return item && hit(item) ? item : [...items].reverse().find(hit);
  }

  function press(e: ReactPointerEvent) {
    if (e.button !== 0) return;
    const it = under(e);
    onPick(it?.id ?? null);
    if (it) drag(e, it, null);
  }

  function menu(e: MouseEvent) {
    e.preventDefault();
    const it = under(e);
    if (it) onMenu(it.id, e);
  }

  function key(e: KeyboardEvent) {
    const n = e.shiftKey ? 10 : 1;
    const by = { ArrowLeft: [-n, 0], ArrowRight: [n, 0], ArrowUp: [0, -n], ArrowDown: [0, n] }[e.key];
    if (!by || !item || !size || !shown || item.locked) return;
    e.preventDefault();
    const { transform } = moved(shown, size, layout, by[0], by[1], 0);
    setDraft({ id: item.id, transform });
    void save(item.id, transform);
  }

  const box = item && size && shown && boxOf(shown, size, layout);
  return (
    // A little wider than the picture, so handles at its edge can be grabbed.
    <div className="absolute -inset-2 overflow-hidden">
      <div ref={stage} role="application" aria-label="Move layers" tabIndex={0} onPointerDown={press} onContextMenu={menu} onKeyDown={key} className="absolute inset-2 outline-none">
        {box && (
          <div
            data-testid="layer-frame"
            className={cx("absolute outline outline-2", item.locked ? "outline-dashed outline-muted" : "cursor-move outline-accent-bright", !item.visible && "opacity-50")}
            style={{ left: box.x * scale, top: box.y * scale, transformOrigin: "0 0", transform: `rotate(${shown.rotation}deg) scale(${Math.sign(box.width)}, ${Math.sign(box.height)})`, width: Math.abs(box.width) * scale, height: Math.abs(box.height) * scale }}
          >
            {!item.locked && isUpright(shown) &&
              HANDLES.map((h) => (
                <span
                  key={h}
                  data-handle={h}
                  onPointerDown={(e) => {
                    if (e.button !== 0) return;
                    e.stopPropagation();
                    drag(e, item, h);
                  }}
                  className={cx("absolute size-3 rounded-sm border border-white bg-accent", HANDLE_POS[h])}
                />
              ))}
          </div>
        )}
        {guides.x.map((x) => <span key={`x${x}`} className="pointer-events-none absolute top-0 h-full w-px bg-pink-400" style={{ left: x * scale }} />)}
        {guides.y.map((y) => <span key={`y${y}`} className="pointer-events-none absolute left-0 h-px w-full bg-pink-400" style={{ top: y * scale }} />)}
      </div>
    </div>
  );
}
