// The `rogue` API that plugin code sees. It runs before the plugin, inside
// the same sandbox, and talks to Rogue Studio through one native function
// (`host.call`) that checks every request against the plugin's permissions.
// `host` is removed from the global scope before the plugin runs.
(function (host) {
  "use strict";
  const handlers = new Map();
  const actions = new Map();
  const timers = new Map();
  const pending = new Map();
  let nextTimer = 1;

  const call = (op, args) => {
    const r = host.call(op, JSON.stringify(args === undefined ? null : args));
    return r === undefined || r === "" ? undefined : JSON.parse(r);
  };
  const text = (v) => {
    if (typeof v === "string") return v;
    // QuickJS throws null when it can't even allocate an error (memory limit).
    if (v === null || v === undefined) return "it ran out of memory (or threw nothing)";
    if (v instanceof Error) return v.stack ? `${v.message}\n${v.stack}` : String(v.message);
    try {
      return JSON.stringify(v);
    } catch {
      return String(v);
    }
  };
  const log = (level) => (...args) => call("log", { level, message: args.map(text).join(" ") });
  const report = (where, e) => log("error")(`${where}:`, e);
  const settle = (where, r) => {
    if (r && typeof r.then === "function") r.then(undefined, (e) => report(where, e));
  };

  function dispatch(kind, json) {
    const d = json ? JSON.parse(json) : null;
    if (kind === "event") {
      for (const fn of handlers.get(d.type) || []) {
        try {
          settle(`"${d.type}" handler`, fn(d.data));
        } catch (e) {
          report(`"${d.type}" handler`, e);
        }
      }
    } else if (kind === "timer") {
      const t = timers.get(d.id);
      if (!t) return;
      if (!t.repeat) timers.delete(d.id);
      try {
        settle("timer", t.fn(...t.args));
      } catch (e) {
        report("timer", e);
      }
    } else if (kind === "http") {
      const p = pending.get(d.id);
      if (!p) return;
      pending.delete(d.id);
      if (d.error) p.reject(new Error(d.error));
      else
        p.resolve(
          Object.freeze({
            status: d.status,
            ok: d.status >= 200 && d.status < 300,
            headers: d.headers,
            text: () => d.body,
            json: () => JSON.parse(d.body),
          }),
        );
    } else if (kind === "action") {
      const fn = actions.get(d.id);
      Promise.resolve()
        .then(() => {
          if (!fn) throw new Error(`The plugin didn't register the action "${d.id}" (rogue.action).`);
          return fn(d.params, Object.freeze({ event: d.event }));
        })
        .then(
          (value) => call("actionDone", { callId: d.callId, ok: true, value: value === undefined ? null : value }),
          (e) => call("actionDone", { callId: d.callId, ok: false, error: e && e.message ? String(e.message) : String(e) }),
        );
    }
  }
  host.setDispatcher(dispatch);

  const addTimer = (fn, ms, args, repeat) => {
    if (typeof fn !== "function") throw new TypeError("A timer needs a function.");
    const id = nextTimer++;
    call("timer", { id, ms: Number(ms) || 0, repeat });
    timers.set(id, { fn, args, repeat });
    return id;
  };
  const clearTimer = (id) => {
    if (timers.delete(id)) call("clearTimer", { id });
  };

  const rogue = {
    plugin: Object.freeze(call("info")),
    /** rogue.on("chat" | "alert" | "streamStarted" | …, handler) */
    on(type, fn) {
      if (typeof fn !== "function") throw new TypeError("rogue.on needs a function.");
      call("subscribe", { type: String(type) });
      if (!handlers.has(type)) handlers.set(type, []);
      handlers.get(type).push(fn);
    },
    /** rogue.action("id", async (params, ctx) => result): an action declared in plugin.json. */
    action(id, fn) {
      if (typeof fn !== "function") throw new TypeError("rogue.action needs a function.");
      call("registerAction", { id: String(id) });
      actions.set(String(id), fn);
    },
    /** Starts workflows that use this plugin event (declared in plugin.json "triggers"). */
    emit: (trigger, data) => call("emit", { trigger: String(trigger), data: data === undefined ? {} : data }),
    log: log("info"),
    chat: Object.freeze({
      send: (message, opts) => call("chat.send", { text: String(message), platform: (opts && opts.platform) || null }),
    }),
    scenes: Object.freeze({
      list: () => call("scenes.list"),
      current: () => call("scenes.current"),
      switchTo: (scene) => call("scenes.switch", { scene: String(scene) }),
      setSourceVisible: (scene, source, visible) => call("scenes.sourceVisible", { scene: String(scene), source: String(source), visible: !!visible }),
    }),
    recording: Object.freeze({
      start: () => call("recording.start"),
      stop: () => call("recording.stop"),
      saveReplay: () => call("recording.saveReplay"),
    }),
    variables: Object.freeze({
      get: (name) => call("variables.get", { name: String(name) }),
      set: (name, value) => call("variables.set", { name: String(name), value: String(value) }),
    }),
    storage: Object.freeze({
      get: (key) => call("storage.get", { key: String(key) }),
      set: (key, value) => call("storage.set", { key: String(key), value: value === undefined ? null : value }),
      delete: (key) => call("storage.delete", { key: String(key) }),
      keys: () => call("storage.keys"),
    }),
    settings: Object.freeze({
      get: (key) => call("settings.get", { key: String(key) }),
    }),
    widgets: Object.freeze({
      send: (widget, data) => call("widgets.send", { widget: String(widget), data: data === undefined ? null : data }),
    }),
    http: Object.freeze({
      fetch(url, opts) {
        const o = opts || {};
        return new Promise((resolve, reject) => {
          const id = call("http", {
            url: String(url),
            method: o.method ? String(o.method).toUpperCase() : "GET",
            headers: o.headers || {},
            body: o.body === undefined || o.body === null ? null : typeof o.body === "string" ? o.body : JSON.stringify(o.body),
          });
          pending.set(id, { resolve, reject });
        });
      },
    }),
  };

  Object.defineProperty(globalThis, "rogue", { value: Object.freeze(rogue), enumerable: true });
  globalThis.console = Object.freeze({ log: log("info"), info: log("info"), debug: log("debug"), warn: log("warn"), error: log("error") });
  globalThis.setTimeout = (fn, ms, ...args) => addTimer(fn, ms, args, false);
  globalThis.setInterval = (fn, ms, ...args) => addTimer(fn, ms, args, true);
  globalThis.clearTimeout = clearTimer;
  globalThis.clearInterval = clearTimer;
})(globalThis.__host);
delete globalThis.__host;
