# Plugins

Plugins add features to Rogue Studio: chat games, polls, reminders, data
from websites, new automation steps and overlay widgets. Each plugin runs in
a sandbox and can only do what you allowed when you installed it.

![Plugins page](screenshots/plugins.png)

## Using plugins

- **Install**: Plugins › **Install from file** (a `.rogueplugin` or `.zip`),
  or install one of the **Examples**. Rogue Studio shows what the plugin
  asks to do before anything is installed.
- **On/off, restart, settings, log, uninstall**: select the plugin. Secret
  settings (API keys) are kept in your system's keychain and never shown
  again.
- **In Automation**: plugins can add **steps** (Add step › Plugin step) and
  **triggers** (Trigger › Plugin event; their data is `{payload.NAME}`).
- **In Overlays**: plugin widgets appear at the top of **Add widget**. They
  show in browser sources (like custom code widgets).

![Install dialog](screenshots/plugin-install.png)

### What plugins can and can't do

| Permission | Means |
|---|---|
| `events:chat` | Read chat messages from your connected chats |
| `events:alerts` | See follows, subscriptions, cheers, raids and other alerts |
| `events:stream` | Know when you go live, record or switch scenes |
| `chat:send` | Send chat messages as you (or your bot) |
| `scenes:read` | See the names of your scenes and sources |
| `scenes:control` | Switch scenes and show or hide sources |
| `recording:control` | Start and stop recording and save replays |
| `variables:read` / `variables:write` | Read / change automation variables |
| `overlays:send` | Send data to its own overlay widgets |
| `network` | Connect to the listed websites only (HTTPS) |

Without permissions a plugin can still keep its own data, have settings,
use timers, write to its log, and add steps and triggers.

A plugin **can't**: read or write your files, start programs, see your
stream keys or passwords, read other plugins' data, connect anywhere not
listed (or to your own network), or keep running when it's slow: plugins
that hang are stopped. Only install plugins from people you trust: a
plugin can do everything it was allowed.

![A plugin that tried to escape](screenshots/plugin-sandbox.png)

## Writing a plugin

A plugin is a folder with `plugin.json` and a JavaScript file. Zip the
folder (or its contents) and rename it to `.rogueplugin` to share it.

```
my-plugin/
  plugin.json
  main.js
  widget/            (optional)
    index.html  style.css  widget.js
```

### plugin.json

```json
{
  "id": "com.yourname.hello",
  "name": "Hello",
  "version": "1.0.0",
  "author": "Your name",
  "description": "Says hello to new chatters.",
  "main": "main.js",
  "permissions": ["events:chat", "chat:send"],
  "network": [],
  "settings": [
    { "key": "greeting", "label": "Greeting", "type": "text", "default": "Welcome", "maxLength": 50 }
  ],
  "actions": [
    { "id": "wave", "label": "Wave at someone", "params": [{ "key": "who", "label": "Name", "type": "text" }] }
  ],
  "triggers": [{ "id": "greeted", "label": "Someone was greeted", "fields": ["user"] }],
  "widgets": []
}
```

- `id`: 3–64 lower-case letters, digits, `.` `-` `_` (reverse domain style).
- `settings` and action `params`: `type` is `text`, `number` (with `min`,
  `max`), `toggle`, `select` (with `options: [{ "value", "label" }]`) or
  `secret` (settings only; kept in the keychain). Optional `default`,
  `help`, `maxLength`.
- `network`: public host names only (no IP addresses or local names), and
  `"network"` must be in `permissions`.
- `widgets`: `{ "id", "name", "html", "css"?, "js"?, "width", "height" }`
  with paths inside the package.
- Limits: 5 MB, 200 files; scripts, styles, text and images only.

### The `rogue` API

```js
// Events (each needs its permission; settingsChanged needs none)
rogue.on("chat", (m) => {});        // m.platform, m.user, m.text, m.role
rogue.on("alert", (a) => {});       // a.kind, a.platform, a.user, a.amount, a.message
rogue.on("streamStarted", () => {}); // also streamStopped, recordingStarted,
                                     // recordingStopped, sceneChanged ({ sceneId })
rogue.on("settingsChanged", () => {});

// Automation steps (declared in "actions"). Return a value or a promise;
// the result shows in the run log, a thrown error fails the step.
rogue.action("wave", async (params, ctx) => `Waved at ${params.who}`); // ctx.event: user, message, amount…

// Start workflows that use your trigger (declared in "triggers")
rogue.emit("greeted", { user: "Ana" });

rogue.chat.send("Hello!", { platform: "twitch" }); // platform optional: all chats
rogue.scenes.list();                    // [{ id, name, live, sources: [{ id, name, visible }] }]
rogue.scenes.current();                 // { id, name }
rogue.scenes.switchTo("Be right back"); // name or id
rogue.scenes.setSourceVisible("Game", "Webcam", false);
rogue.recording.start(); rogue.recording.stop(); rogue.recording.saveReplay();
rogue.variables.get("deaths"); rogue.variables.set("deaths", 3);
rogue.storage.get("key"); rogue.storage.set("key", { any: "json" }); rogue.storage.delete("key"); rogue.storage.keys();
rogue.settings.get("greeting");         // secrets too
rogue.widgets.send("poll", { counts: [1, 2] });
const r = await rogue.http.fetch("https://api.example.org/x", { method: "POST", headers: { "Content-Type": "application/json" }, body: { a: 1 } });
r.status; r.ok; r.headers; r.text(); r.json();
rogue.log("shown in the plugin's log"); console.warn("so is this");
setTimeout(fn, ms); setInterval(fn, ms); clearTimeout(id); clearInterval(id);
rogue.plugin; // { id, name, version }
```

Calls without the permission, to undeclared triggers/widgets/actions, or
over the rate limit throw an `Error` with the reason. JavaScript is ES2023
(QuickJS): no `require`, `import`, DOM, `fetch` or Node APIs.

### Widgets

Widget code runs like a custom code widget (sandboxed, no network). Rogue
Studio adds `Rogue.onPlugin(fn)`, which receives what your plugin sends with
`rogue.widgets.send(id, data)`:

```js
Rogue.onPlugin((data) => { document.getElementById("count").textContent = data.count; });
```

### Limits

| | |
|---|---|
| Memory | 32 MB |
| Each event, timer or promise chain | 500 ms (3 overruns in 10 minutes stop the plugin) |
| Starting (running main.js) | 2 s |
| An automation step | 10 s |
| Timers | 50 at once; intervals at least 1 s |
| Chat messages | 20 a minute |
| HTTP | 30 a minute, 4 at once, 10 s, 1 MB responses, 256 KB bodies |
| Triggers | 60 a minute |
| Storage | 1 MB, 1,000 keys, 64 KB per value |

### Examples

`plugins/examples/` has four complete plugins: **dice-roller** (chat, a
step and a trigger), **hydration-reminder** (stream events, timers),
**chat-poll** (a widget, storage, step parameters) and **weather** (the
network allowlist with two Open-Meteo hosts).
