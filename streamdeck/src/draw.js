// Key faces, drawn as SVG at 144×144 (the Stream Deck app scales them).

const BG = "#0e0f12";
const TEXT = "#f4f4f5";
const DIM = "#a1a1aa";
const RED = "#ef4444";
const VIOLET = "#7c3aed";
const ROSE = "#f43f5e";

// Icons in a 48×48 box, in the current colour.
export const ICONS = {
  golive: '<circle cx="24" cy="24" r="5.5" fill="currentColor"/><path d="M14.5 14.5a13.4 13.4 0 0 0 0 19M33.5 14.5a13.4 13.4 0 0 1 0 19M8 8a22.6 22.6 0 0 0 0 32M40 8a22.6 22.6 0 0 1 0 32" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round"/>',
  record: '<circle cx="24" cy="24" r="19" fill="none" stroke="currentColor" stroke-width="4"/><circle cx="24" cy="24" r="10" fill="currentColor"/>',
  scene: '<rect x="5" y="9" width="38" height="26" rx="4" fill="none" stroke="currentColor" stroke-width="4"/><path d="M16 42h16" stroke="currentColor" stroke-width="4" stroke-linecap="round"/>',
  workflow: '<path d="M27 4 9 27h13l-2 17 19-25H26z" fill="currentColor"/>',
  mic: '<rect x="17" y="4" width="14" height="25" rx="7" fill="currentColor"/><path d="M9 22a15 15 0 0 0 30 0M24 37v7" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round"/>',
  replay: '<path d="M10 25a15 15 0 1 0 5-11" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round"/><path d="M17 5v11H6" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round" stroke-linejoin="round"/>',
  variable: '<path d="M19 6 13 42M35 6l-6 36M8 17h34M6 31h34" fill="none" stroke="currentColor" stroke-width="4" stroke-linecap="round"/>',
  heart: '<path d="M24 43C10 33 4 25 4 16.500A10.800 10.800 0 0 1 24 11a10.800 10.800 0 0 1 20 5.500C44 25 38 33 24 43z" fill="currentColor"/>',
};

const esc = (s) => String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

/** Splits a label over at most two lines of about `max` characters. */
export function wrap(text, max = 11) {
  const words = String(text ?? "").trim().split(/\s+/).filter(Boolean);
  const lines = [""];
  for (const w of words) {
    const next = lines.at(-1) ? `${lines.at(-1)} ${w}` : w;
    if (next.length <= max || !lines.at(-1)) lines[lines.length - 1] = next;
    else if (lines.length < 2) lines.push(w);
    else lines[1] = `${lines[1]} ${w}`;
  }
  return lines.map((l) => (l.length > max + 1 ? `${l.slice(0, max)}…` : l)).filter(Boolean);
}

const label = (text, color, y = 122) => {
  const lines = wrap(text);
  const top = lines.length > 1 ? y - 20 : y;
  return lines.map((l, i) => `<text x="72" y="${top + i * 22}" font-size="20" font-weight="600" fill="${color}">${esc(l)}</text>`).join("");
};

/**
 * One key. `icon` with a `text` below, or a big `value` with a `text` below.
 * `on`: lit background. `slash`: crossed-out icon.
 */
export function key({ icon, value, text = "", on = null, color = TEXT, slash = false, dim = false }) {
  const bg = on ?? BG;
  const fg = dim ? DIM : color;
  const two = wrap(text).length > 1;
  let body = "";
  if (value !== undefined) {
    const v = String(value);
    const size = v.length <= 2 ? 72 : v.length === 3 ? 58 : v.length <= 5 ? 40 : v.length <= 8 ? 26 : 19;
    const shown = v.length > 12 ? `${v.slice(0, 11)}…` : v;
    body = `<text x="72" y="${(two ? 52 : 60) + size * 0.36}" font-size="${size}" font-weight="700" fill="${fg}">${esc(shown)}</text>`;
  } else if (icon) {
    const s = two ? 1.15 : 1.35;
    const [x, y] = [72 - 24 * s, (two ? 44 : 54) - 24 * s];
    body = `<g transform="translate(${x} ${y}) scale(${s})" color="${fg}">${ICONS[icon]}${slash ? `<path d="M6 6l36 36" stroke="${bg}" stroke-width="10"/><path d="M6 6l36 36" stroke="currentColor" stroke-width="4" stroke-linecap="round"/>` : ""}</g>`;
  }
  return `<svg xmlns="http://www.w3.org/2000/svg" width="144" height="144" viewBox="0 0 144 144"><rect width="144" height="144" fill="${bg}"/><g font-family="Inter, 'Segoe UI', 'Helvetica Neue', Arial, sans-serif" text-anchor="middle">${body}${label(text, dim ? DIM : TEXT)}</g></svg>`;
}

/** 1:02:03, or 12:34 under an hour. */
export function clock(ms) {
  const s = Math.max(0, Math.floor(ms / 1000));
  const two = (n) => String(n).padStart(2, "0");
  const h = Math.floor(s / 3600);
  return h ? `${h}:${two(Math.floor(s / 60) % 60)}:${two(s % 60)}` : `${two(Math.floor(s / 60))}:${two(s % 60)}`;
}

/** What a key shows for its settings and the current state. */
export function face(kind, settings, link, now = Date.now()) {
  const s = settings ?? {};
  const st = link.state;
  const icon = { golive: "golive", record: "record", scene: "scene", workflow: "workflow", mute: "mic", variable: "variable", replay: "replay", heartrate: "heart" }[kind];
  const own = (d) => s.label?.trim() || d;
  if (link.status === "pairing") return key({ value: link.code, text: "Allow in Rogue Studio", color: "#c4b5fd" });
  if (link.status === "denied") return key({ icon, text: "Press to ask again", dim: true });
  if (link.status === "update") return key({ icon, text: "Update this plugin", dim: true });
  if (link.status !== "ready" || !st) return key({ icon, text: own("Open Rogue Studio"), dim: true });
  switch (kind) {
    case "golive":
      return st.live ? key({ icon, on: RED, text: own(clock(now - (st.liveSince ?? now))) }) : key({ icon, text: own("Go Live") });
    case "record":
      return st.recording ? key({ icon, on: "#7f1d1d", text: own(clock(now - (st.recordingSince ?? now))) }) : key({ icon, text: own("Record") });
    case "scene": {
      const c = st.scenes.find((x) => x.id === s.sceneId);
      if (!c) return key({ icon, text: s.sceneId ? "Scene is gone" : "Choose a scene", dim: true });
      return key({ icon, on: st.scene === c.id ? VIOLET : null, text: own(c.name) });
    }
    case "workflow": {
      const w = st.workflows.find((x) => x.id === s.workflowId);
      if (!w) return key({ icon, text: s.workflowId ? "Workflow is gone" : "Choose a workflow", dim: true });
      return key({ icon, color: "#c4b5fd", text: own(w.name) });
    }
    case "mute": {
      const src = st.sources.find((x) => x.ids.includes(s.sourceId));
      if (!src) return key({ icon, text: s.sourceId ? "Source is gone" : "Choose a source", dim: true });
      return key({ icon, slash: src.muted, on: src.muted ? RED : null, text: own(src.name) });
    }
    case "variable": {
      const name = s.name?.trim();
      if (!name) return key({ icon, text: "Choose a variable", dim: true });
      return key({ value: st.vars[name] ?? "0", text: own(name) });
    }
    case "heartrate":
      return st.heartRate == null ? key({ icon, text: own("No heart rate"), dim: true }) : key({ value: st.heartRate, color: ROSE, text: own("bpm") });
    default:
      return key({ icon, text: own("Save replay") });
  }
}
