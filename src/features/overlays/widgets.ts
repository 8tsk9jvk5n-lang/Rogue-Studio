// Pure helpers for the overlay editor: widget defaults, colours and snapping.

import type { ActivityKind, Rgba, TextStyle, Widget, WidgetKind, WidgetType } from "../../lib/types";

export const ACTIVITY_LABELS: Record<ActivityKind, string> = {
  follow: "Follows",
  subscribe: "Subscriptions",
  giftSubs: "Gifted subs / memberships",
  cheer: "Cheers (bits)",
  raid: "Raids",
  superChat: "Super Chats & Stickers",
  membership: "Memberships",
  giveawayWinner: "Giveaway winners",
  firstChat: "First message (since Rogue Studio started)",
  tip: "Tips (Streamlabs, StreamElements)",
  charityDonation: "Charity donations (Tiltify, Extra Life)",
  crowdControl: "Crowd Control effects",
};
export const ALL_ACTIVITIES = Object.keys(ACTIVITY_LABELS) as ActivityKind[];

/** Text shown when a kind has no custom alert text (matches the Rust defaults). */
export const DEFAULT_TEMPLATES: Record<ActivityKind, string> = {
  follow: "{user} followed",
  subscribe: "{user} subscribed {amount}",
  giftSubs: "{user} gifted {amount}",
  cheer: "{user} cheered {amount}",
  raid: "{user} raided with {amount}",
  superChat: "{user} sent {amount}",
  membership: "{user} became a member {amount}",
  giveawayWinner: "{user} won the giveaway",
  firstChat: "Welcome, {user}!",
  tip: "{user} tipped {amount}",
  charityDonation: "{user} donated {amount}",
  crowdControl: "{user} sent {amount}",
};

export const WIDGET_TYPES: { type: WidgetType; label: string; hint: string }[] = [
  { type: "chatBox", label: "Chat box", hint: "Chat from every connected platform" },
  { type: "alerts", label: "Alerts", hint: "Follows, subs, cheers, raids, Super Chats…" },
  { type: "recentEvents", label: "Recent events", hint: "The latest follows, subs and more" },
  { type: "goal", label: "Goal", hint: "A progress bar you update" },
  { type: "countdown", label: "Countdown", hint: "Counts down to a time" },
  { type: "viewerCount", label: "Viewer count", hint: "As reported by each platform" },
  { type: "heartRate", label: "Heart rate", hint: "From Pulsoid or HypeRate, with a beating heart" },
  { type: "leaderboard", label: "Leaderboard", hint: "Top loyalty points" },
  { type: "nowPlaying", label: "Now playing", hint: "Song from a text file your music app writes" },
  { type: "text", label: "Text", hint: "Any text" },
  { type: "image", label: "Image", hint: "PNG, JPEG, GIF or WebP" },
  { type: "shape", label: "Shape", hint: "Rectangle with rounded corners" },
  { type: "custom", label: "Custom code", hint: "Your own HTML, CSS and JavaScript (browser sources only)" },
];

export function typeLabel(t: WidgetType) {
  return WIDGET_TYPES.find((w) => w.type === t)?.label ?? t;
}

export const style = (size: number, extra: Partial<TextStyle> = {}): TextStyle => ({ font: "", size, color: 0xffffffff, bold: false, italic: false, align: "left", shadow: true, outline: 0, ...extra });

export function defaultKind(t: WidgetType, now = Date.now()): WidgetKind {
  switch (t) {
    case "text":
      return { type: "text", text: "Your text", style: style(48, { bold: true }), background: 0, padding: 0 };
    case "image":
      return { type: "image", path: "", fit: "contain" };
    case "shape":
      return { type: "shape", fill: 0x7c3aedcc, radius: 16, borderColor: 0, borderWidth: 0 };
    case "chatBox":
      return { type: "chatBox", style: style(26), maxLines: 10, hideAfterSecs: 0, showPlatform: true, hideCommands: false, background: 0x0e0f1299, padding: 16 };
    case "alerts":
      return { type: "alerts", style: style(48, { bold: true, align: "center" }), background: 0x7c3aede6, durationSecs: 6, kinds: ALL_ACTIVITIES.filter((k) => k !== "firstChat"), templates: {}, imagePath: "" };
    case "recentEvents":
      return { type: "recentEvents", style: style(24), background: 0x0e0f1299, maxItems: 5, kinds: ALL_ACTIVITIES.filter((k) => k !== "firstChat") };
    case "goal":
      return { type: "goal", title: "Goal", current: 0, target: 100, style: style(28, { bold: true }), barColor: 0xa78bfaff, trackColor: 0xffffff33 };
    case "countdown":
      return { type: "countdown", targetMs: now + 5 * 60_000, label: "", doneText: "Starting now", style: style(64, { bold: true, align: "center" }), background: 0 };
    case "leaderboard":
      return { type: "leaderboard", title: "Top viewers", count: 5, style: style(24), background: 0x0e0f1299 };
    case "nowPlaying":
      return { type: "nowPlaying", filePath: "", prefix: "♪", style: style(28), background: 0x0e0f1299 };
    case "viewerCount":
      return { type: "viewerCount", label: "Viewers", platform: "", style: style(32, { bold: true }), background: 0x0e0f1299 };
    case "heartRate":
      return { type: "heartRate", label: "", showUnit: true, beat: true, heartColor: 0xf43f5eff, highBpm: 0, highColor: 0xf43f5eff, style: style(44, { bold: true }), background: 0x0e0f1299 };
    case "custom":
      return {
        type: "custom",
        html: '<div id="last">Waiting for chat…</div>',
        css: "#last { color: white; font: 600 28px system-ui; text-shadow: 0 2px 4px #000a; }",
        js: "Rogue.on('chat', (m) => {\n  document.getElementById('last').textContent = m.user + ': ' + m.text;\n});",
      };
  }
}

const DEFAULT_SIZE: Record<WidgetType, [number, number]> = {
  text: [600, 100],
  image: [400, 300],
  shape: [400, 200],
  chatBox: [500, 600],
  alerts: [900, 150],
  recentEvents: [400, 260],
  goal: [600, 90],
  countdown: [500, 120],
  leaderboard: [400, 260],
  nowPlaying: [600, 70],
  viewerCount: [280, 70],
  heartRate: [280, 80],
  custom: [500, 120],
};

export function newWidget(t: WidgetType, canvas: { width: number; height: number }, existing: Widget[], id: string = crypto.randomUUID()): Widget {
  const [dw, dh] = DEFAULT_SIZE[t];
  const s = Math.min(1, (canvas.width * 0.8) / dw, (canvas.height * 0.8) / dh);
  const width = Math.round(dw * s);
  const height = Math.round(dh * s);
  const base = typeLabel(t);
  let name = base;
  for (let n = 2; existing.some((w) => w.name === name); n++) name = `${base} ${n}`;
  return { id, name, x: Math.round((canvas.width - width) / 2), y: Math.round((canvas.height - height) / 2), width, height, opacity: 1, visible: true, locked: false, kind: defaultKind(t) };
}

// ------------------------------------------------------------------ colours

export function rgbaToHex(c: Rgba): string {
  return "#" + ((c >>> 8) & 0xffffff).toString(16).padStart(6, "0");
}
export function rgbaAlpha(c: Rgba): number {
  return (c >>> 0) & 0xff;
}
export function toRgba(hex: string, alpha: number): Rgba {
  const rgb = parseInt(hex.replace("#", ""), 16) & 0xffffff;
  return ((rgb << 8) | (Math.round(Math.min(255, Math.max(0, alpha))) & 0xff)) >>> 0;
}
export function rgbaCss(c: Rgba): string {
  return `rgba(${(c >>> 24) & 0xff}, ${(c >>> 16) & 0xff}, ${(c >>> 8) & 0xff}, ${((c & 0xff) / 255).toFixed(3)})`;
}

// ------------------------------------------------------------------ snapping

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

export function localDateTime(ms: number): string {
  const d = new Date(ms);
  const p = (n: number) => String(n).padStart(2, "0");
  return `${d.getFullYear()}-${p(d.getMonth() + 1)}-${p(d.getDate())}T${p(d.getHours())}:${p(d.getMinutes())}`;
}
