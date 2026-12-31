// Pure helpers for editors where boxes are moved and resized with the mouse.

export interface Box {
  x: number;
  y: number;
  width: number;
  height: number;
}
export interface Guides {
  x: number[];
  y: number[];
}

function lines(boxes: Box[], canvas: { width: number; height: number }) {
  const xs = [0, canvas.width / 2, canvas.width];
  const ys = [0, canvas.height / 2, canvas.height];
  for (const b of boxes) {
    xs.push(b.x, b.x + b.width / 2, b.x + b.width);
    ys.push(b.y, b.y + b.height / 2, b.y + b.height);
  }
  return { xs, ys };
}

function nearest(edges: number[], targets: number[], threshold: number): { delta: number; at: number } | null {
  let best: { delta: number; at: number } | null = null;
  for (const e of edges)
    for (const t of targets) {
      const d = t - e;
      if (Math.abs(d) <= threshold && (!best || Math.abs(d) < Math.abs(best.delta))) best = { delta: d, at: t };
    }
  return best;
}

/** Moves `box` so its edges or centre line up with the canvas or other widgets when close. */
export function snapMove(box: Box, others: Box[], canvas: { width: number; height: number }, threshold: number): { box: Box; guides: Guides } {
  const { xs, ys } = lines(others, canvas);
  const sx = nearest([box.x, box.x + box.width / 2, box.x + box.width], xs, threshold);
  const sy = nearest([box.y, box.y + box.height / 2, box.y + box.height], ys, threshold);
  return {
    box: { ...box, x: box.x + (sx?.delta ?? 0), y: box.y + (sy?.delta ?? 0) },
    guides: { x: sx ? [sx.at] : [], y: sy ? [sy.at] : [] },
  };
}

export type Handle = "n" | "s" | "e" | "w" | "ne" | "nw" | "se" | "sw";

/** Resizes from `start` by (dx, dy) on the given handle, snapping the moving edges. */
export function resizeBox(start: Box, handle: Handle, dx: number, dy: number, others: Box[], canvas: { width: number; height: number }, threshold: number): { box: Box; guides: Guides } {
  const { xs, ys } = lines(others, canvas);
  let { x, y, width, height } = start;
  const guides: Guides = { x: [], y: [] };
  if (handle.includes("e")) {
    let right = start.x + start.width + dx;
    const s = nearest([right], xs, threshold);
    if (s) {
      right += s.delta;
      guides.x.push(s.at);
    }
    width = Math.max(10, right - start.x);
  }
  if (handle.includes("w")) {
    let left = start.x + dx;
    const s = nearest([left], xs, threshold);
    if (s) {
      left += s.delta;
      guides.x.push(s.at);
    }
    left = Math.min(left, start.x + start.width - 10);
    width = start.x + start.width - left;
    x = left;
  }
  if (handle.includes("s")) {
    let bottom = start.y + start.height + dy;
    const s = nearest([bottom], ys, threshold);
    if (s) {
      bottom += s.delta;
      guides.y.push(s.at);
    }
    height = Math.max(10, bottom - start.y);
  }
  if (handle.includes("n")) {
    let top = start.y + dy;
    const s = nearest([top], ys, threshold);
    if (s) {
      top += s.delta;
      guides.y.push(s.at);
    }
    top = Math.min(top, start.y + start.height - 10);
    height = start.y + start.height - top;
    y = top;
  }
  return { box: { x: Math.round(x), y: Math.round(y), width: Math.round(width), height: Math.round(height) }, guides };
}

export const HANDLES: Handle[] = ["nw", "n", "ne", "e", "se", "s", "sw", "w"];
/** Where each handle sits on its box, and its mouse pointer. */
export const HANDLE_POS: Record<Handle, string> = {
  nw: "-left-1.5 -top-1.5 cursor-nwse-resize",
  n: "left-1/2 -top-1.5 -translate-x-1/2 cursor-ns-resize",
  ne: "-right-1.5 -top-1.5 cursor-nesw-resize",
  e: "-right-1.5 top-1/2 -translate-y-1/2 cursor-ew-resize",
  se: "-right-1.5 -bottom-1.5 cursor-nwse-resize",
  s: "left-1/2 -bottom-1.5 -translate-x-1/2 cursor-ns-resize",
  sw: "-left-1.5 -bottom-1.5 cursor-nesw-resize",
  w: "-left-1.5 top-1/2 -translate-y-1/2 cursor-ew-resize",
};
