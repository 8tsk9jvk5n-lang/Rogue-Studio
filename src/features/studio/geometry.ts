// Pure helpers for moving and resizing layers in the preview. Everything is in
// canvas pixels; a transform means the same here as in the engine (libobs):
// the layer turns around its top left corner.

import { snapMove, resizeBox, type Box, type Guides, type Handle } from "../../lib/boxes";
import type { LayerSize, Transform } from "../../lib/types";

export interface Canvas {
  width: number;
  height: number;
}

const NO_GUIDES: Guides = { x: [], y: [] };
const MIN_SCALE = 0.01;
const MAX_SCALE = 100;

function turn(x: number, y: number, degrees: number) {
  const a = (degrees * Math.PI) / 180;
  return { x: x * Math.cos(a) - y * Math.sin(a), y: x * Math.sin(a) + y * Math.cos(a) };
}

/** The layer's picture after cropping, before scaling. */
function cropped(t: Transform, size: LayerSize) {
  return { width: Math.max(1, size.width - t.cropLeft - t.cropRight), height: Math.max(1, size.height - t.cropTop - t.cropBottom) };
}

/** The same place and size without "fit to canvas", so it can be changed. */
export function unfit(t: Transform, size: LayerSize, canvas: Canvas): Transform {
  if (!t.fit) return t;
  const c = cropped(t, size);
  const s = Math.min(canvas.width / c.width, canvas.height / c.height);
  const at = turn((canvas.width - c.width * s) / 2, (canvas.height - c.height * s) / 2, t.rotation);
  return { ...t, fit: false, x: at.x, y: at.y, scaleX: s, scaleY: s };
}

/** Where the layer is, before turning. Width or height is negative when it's mirrored. */
export function boxOf(t: Transform, size: LayerSize, canvas: Canvas): Box {
  const u = unfit(t, size, canvas);
  const c = cropped(t, size);
  return { x: u.x, y: u.y, width: c.width * u.scaleX, height: c.height * u.scaleY };
}

/** Turned and mirrored layers can be moved, but not resized with the mouse. */
export const isUpright = (t: Transform) => t.rotation % 360 === 0 && (t.fit || (t.scaleX > 0 && t.scaleY > 0));

export function contains(t: Transform, size: LayerSize, canvas: Canvas, point: { x: number; y: number }): boolean {
  const b = boxOf(t, size, canvas);
  const p = turn(point.x - b.x, point.y - b.y, -t.rotation);
  const within = (v: number, length: number) => v >= Math.min(0, length) && v <= Math.max(0, length);
  return within(p.x, b.width) && within(p.y, b.height);
}

export function moved(start: Transform, size: LayerSize, canvas: Canvas, dx: number, dy: number, threshold: number): { transform: Transform; guides: Guides } {
  const u = unfit(start, size, canvas);
  const to = { ...boxOf(start, size, canvas), x: Math.round(u.x + dx), y: Math.round(u.y + dy) };
  const { box, guides } = isUpright(start) ? snapMove(to, [], canvas, threshold) : { box: to, guides: NO_GUIDES };
  return { transform: { ...u, x: box.x, y: box.y }, guides };
}

const inRange = (s: number) => Math.min(MAX_SCALE, Math.max(MIN_SCALE, s));

/** Corners keep the layer's shape unless `free`; edges stretch it. */
export function resized(start: Transform, size: LayerSize, canvas: Canvas, handle: Handle, dx: number, dy: number, threshold: number, free: boolean): { transform: Transform; guides: Guides } {
  const u = unfit(start, size, canvas);
  const from = boxOf(start, size, canvas);
  const c = cropped(start, size);
  const { box, guides } = resizeBox(from, handle, dx, dy, [], canvas, threshold);
  let scaleX = handle === "n" || handle === "s" ? u.scaleX : inRange(box.width / c.width);
  let scaleY = handle === "e" || handle === "w" ? u.scaleY : inRange(box.height / c.height);
  let shown = guides;
  if (handle.length === 2 && !free) {
    const [fx, fy] = [scaleX / u.scaleX, scaleY / u.scaleY];
    // The side that lines up with something decides; otherwise the one that was pulled furthest.
    const byWidth = guides.x.length !== guides.y.length ? guides.x.length > 0 : Math.abs(fx - 1) >= Math.abs(fy - 1);
    const f = byWidth ? fx : fy;
    [scaleX, scaleY] = [inRange(u.scaleX * f), inRange(u.scaleY * f)];
    shown = byWidth ? { x: guides.x, y: [] } : { x: [], y: guides.y };
  }
  // The opposite side stays where it is.
  const x = handle.includes("w") ? from.x + from.width - c.width * scaleX : from.x;
  const y = handle.includes("n") ? from.y + from.height - c.height * scaleY : from.y;
  return { transform: { ...u, x, y, scaleX, scaleY }, guides: shown };
}

/** The same size, in the middle of the canvas. */
export function centred(t: Transform, size: LayerSize, canvas: Canvas): Transform {
  const u = unfit(t, size, canvas);
  const c = cropped(t, size);
  const middle = turn((c.width * u.scaleX) / 2, (c.height * u.scaleY) / 2, t.rotation);
  return { ...u, x: canvas.width / 2 - middle.x, y: canvas.height / 2 - middle.y };
}

/** One pixel of the picture is one pixel of the canvas, in the middle. */
export const originalSize = (t: Transform, size: LayerSize, canvas: Canvas): Transform => centred({ ...unfit(t, size, canvas), scaleX: 1, scaleY: 1 }, size, canvas);
