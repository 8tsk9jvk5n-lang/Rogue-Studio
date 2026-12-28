// Settings of one key. Each page's <body data-kind> says which fields to show.
const KIND = document.body.dataset.kind;
const MODES = {
  golive: [["toggle", "Go live / end stream"], ["on", "Only go live"], ["off", "Only end the stream"]],
  record: [["toggle", "Start / stop"], ["on", "Only start"], ["off", "Only stop"]],
  mute: [["toggle", "Mute / unmute"], ["on", "Only mute"], ["off", "Only unmute"]],
};
const FIELDS = {
  golive: [
    { key: "mode", label: "Press to", options: MODES.golive },
    { key: "confirmEnd", label: "End stream by", options: [["hold", "Holding the key"], ["no", "A short press"]], help: "Holding avoids ending a stream by accident." },
  ],
  record: [{ key: "mode", label: "Press to", options: MODES.record }],
  scene: [{ key: "sceneId", label: "Scene", from: "scenes" }],
  workflow: [{ key: "workflowId", label: "Workflow", from: "workflows", help: "Runs even if it's switched off, like \"Run now\"." }],
  mute: [{ key: "sourceId", label: "Source", from: "sources" }, { key: "mode", label: "Press to", options: MODES.mute, help: "Applies in every scene that has this source." }],
  variable: [
    { key: "name", label: "Variable", list: "vars", placeholder: "deaths", help: "Letters, digits and _. A new name creates the variable." },
    { key: "op", label: "Press to", options: [["add", "Add"], ["set", "Set to"], ["show", "Do nothing (only show it)"]] },
    { key: "value", label: "Amount", placeholder: "1", when: (s) => s.op !== "show" },
    { key: "holdValue", label: "Hold to set", placeholder: "nothing", when: (s) => s.op !== "show", help: "For example 0, to reset a counter." },
  ],
  replay: [],
  heartrate: [],
};
let ws, context, action, settings = {}, options = {};

const el = (tag, props = {}, ...kids) => {
  const e = Object.assign(document.createElement(tag), props);
  e.append(...kids);
  return e;
};
const send = (m) => ws.send(JSON.stringify(m));

function save(key, value) {
  settings = { ...settings, [key]: value };
  send({ event: "setSettings", context, payload: settings });
  render();
}

const STATUS = {
  closed: "Rogue Studio isn't open on this computer. Open it to choose from your scenes and workflows.",
  pairing: "Rogue Studio is asking whether this Stream Deck may connect. Press Allow there if it shows the code ",
  denied: "This Stream Deck isn't allowed to control Rogue Studio. Press a Rogue Studio key to ask again.",
  update: "This plugin and Rogue Studio don't match. Install the plugin again from Rogue Studio › Integrations.",
};

function render() {
  const active = document.activeElement?.id;
  const root = document.getElementById("fields");
  root.replaceChildren();
  for (const f of [...FIELDS[KIND], { key: "label", label: "Text", placeholder: "automatic" }]) {
    if (f.when && !f.when(settings)) continue;
    const id = `f-${f.key}`;
    let input;
    if (f.options || f.from) {
      const list = f.options ?? (options[f.from] ?? []).map((o) => [o.id, o.name]);
      let value = settings[f.key] ?? (f.options ? f.options[0][0] : "");
      // A source keeps working when another of its places comes first.
      if (f.from === "sources") value = (options.sources ?? []).find((o) => o.ids.includes(value))?.id ?? value;
      const known = list.some(([v]) => v === value);
      input = el("select", { id }, ...(f.from ? [el("option", { value: "", textContent: "Choose…" })] : []), ...(value && !known ? [el("option", { value, textContent: options.status === "ready" ? "(gone)" : "(saved choice)" })] : []), ...list.map(([v, t]) => el("option", { value: v, textContent: t })));
      input.value = value;
    } else {
      input = el("input", { id, type: "text", maxLength: 200, value: settings[f.key] ?? "", placeholder: f.placeholder ?? "" });
      if (f.list) {
        input.setAttribute("list", `${id}-list`);
        root.append(el("datalist", { id: `${id}-list` }, ...(options[f.list] ?? []).map((v) => el("option", { value: v }))));
      }
    }
    input.addEventListener("change", () => save(f.key, input.value));
    root.append(el("div", { className: "row" }, el("label", { htmlFor: id, textContent: f.label }), input));
    if (f.help) root.append(el("p", { textContent: f.help }));
  }
  if (active) document.getElementById(active)?.focus();
  const status = document.getElementById("status");
  const text = STATUS[options.status];
  status.hidden = !text;
  status.textContent = text ? text + (options.status === "pairing" ? `${options.code}.` : "") : "";
}

// Called by the Stream Deck app.
window.connectElgatoStreamDeckSocket = (port, uuid, registerEvent, _info, actionInfo) => {
  const a = JSON.parse(actionInfo);
  [context, action, settings] = [uuid, a.action, a.payload.settings ?? {}];
  ws = new WebSocket(`ws://127.0.0.1:${port}`);
  ws.onopen = () => {
    send({ event: registerEvent, uuid });
    send({ event: "sendToPlugin", action, context, payload: { event: "options" } });
  };
  ws.onmessage = (e) => {
    const m = JSON.parse(e.data);
    if (m.event === "didReceiveSettings") settings = m.payload.settings;
    else if (m.event === "sendToPropertyInspector" && m.payload?.event === "options") options = m.payload;
    else return;
    // Don't rebuild the field someone is typing in.
    if (document.activeElement?.tagName !== "INPUT") render();
  };
  render();
};
