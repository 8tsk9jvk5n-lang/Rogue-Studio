// What pressing a key does, for its settings and the current state.
// Returns the request to send, `null` for nothing, or an Error to show.

export const HOLD_MS = 800;

const want = (mode, now) => (mode === "on" ? true : mode === "off" ? false : !now);

/** Keys where holding means something of its own. */
export function hasHold(kind, s, st) {
  if (kind === "golive") return !!st?.live && s.confirmEnd !== "no";
  if (kind === "variable") return s.op !== "show" && (s.holdValue ?? "") !== "";
  return false;
}

/** `held`: the key was held; `multi`: part of a multi action (no holding there). */
export function request(kind, s, st, { held = false, multi = false } = {}) {
  switch (kind) {
    case "golive": {
      const on = want(s.mode, st.live);
      if (on === st.live) return null;
      if (on) return { action: "goLive" };
      // Ending a stream by brushing a key would be a disaster.
      return held || multi || s.confirmEnd === "no" ? { action: "endStream" } : null;
    }
    case "record": {
      const on = want(s.mode, st.recording);
      return on === st.recording ? null : { action: on ? "startRecording" : "stopRecording" };
    }
    case "scene":
      return s.sceneId ? { action: "switchScene", sceneId: s.sceneId } : new Error("Choose a scene.");
    case "workflow":
      return s.workflowId ? { action: "runWorkflow", workflowId: s.workflowId } : new Error("Choose a workflow.");
    case "mute": {
      const src = st.sources.find((x) => x.ids.includes(s.sourceId));
      return src ? { action: "mute", ids: src.ids, muted: s.mode === "on" ? "on" : s.mode === "off" ? "off" : "toggle" } : new Error("Choose a source.");
    }
    case "variable": {
      const name = s.name?.trim();
      if (!name) return new Error("Choose a variable.");
      if (s.op === "show") return null;
      if (held) return { action: "setVariable", name, op: "set", value: String(s.holdValue) };
      return { action: "setVariable", name, op: s.op === "set" ? "set" : "add", value: String(s.value ?? "") === "" ? "1" : String(s.value) };
    }
    case "replay":
      return { action: "saveReplay" };
    default:
      return null;
  }
}
