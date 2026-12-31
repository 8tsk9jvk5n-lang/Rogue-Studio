import { ArrowDown, ArrowUp, Copy, Eye, FolderOpen, Play, RefreshCw, Trash2, X } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Field, Notice, Segmented, Select, TextArea, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Action, ActivityKind, Compare, IntegrationCatalog, IntegrationId, SoundOutput, Condition, Overlay, PluginField, PluginInfo, Role, Scene, SceneItem, ToggleOp, Trigger, VoiceOverview, WebhookInfo, Workflow, WorkflowInput } from "../../lib/types";
import { ACTIVITY_LABELS, ALL_ACTIVITIES } from "../overlays/widgets";
import { ACTIONS, CONDITIONS, PLACEHOLDER_HELP, PLATFORMS, TRIGGERS, defaultAction, defaultCondition, defaultTrigger } from "./model";

export interface Refs {
  scenes: Scene[];
  /** Sound that plays in every scene. */
  mixer: SceneItem[];
  overlays: Overlay[];
  plugins: PluginInfo[];
}

const pluginKey = (plugin: string, id: string) => `${plugin}::${id}`;

/** A plugin step's parameter fields, from the plugin's manifest. */
function PluginParams({ fields, params, set }: { fields: PluginField[]; params: Record<string, unknown>; set: (p: Record<string, unknown>) => void }) {
  if (fields.length === 0) return null;
  return (
    <div className="grid grid-cols-2 gap-2">
      {fields.map((f) => {
        const id = fid("pp");
        const v = params[f.key] ?? f.default ?? (f.type === "toggle" ? false : "");
        if (f.type === "toggle") return <Toggle key={f.key} label={f.label} checked={!!v} onChange={(c) => set({ ...params, [f.key]: c })} />;
        if (f.type === "select")
          return (
            <Field key={f.key} label={f.label} htmlFor={id}>
              <Select id={id} value={String(v)} onChange={(e) => set({ ...params, [f.key]: e.target.value })} options={f.options} />
            </Field>
          );
        return (
          <Field key={f.key} label={f.label} htmlFor={id} hint={f.help || (f.type === "text" ? "Placeholders work here." : undefined)}>
            <TextInput
              id={id}
              type={f.type === "number" ? "number" : "text"}
              min={f.min ?? undefined}
              max={f.max ?? undefined}
              value={String(v)}
              onChange={(e) => set({ ...params, [f.key]: f.type === "number" ? Number(e.target.value) : e.target.value })}
            />
          </Field>
        );
      })}
    </div>
  );
}

const ROLES: { value: Role; label: string }[] = [
  { value: "everyone", label: "Everyone" },
  { value: "subscriber", label: "Subscribers and up" },
  { value: "vip", label: "VIPs and up" },
  { value: "moderator", label: "Moderators and up" },
  { value: "broadcaster", label: "Only you" },
];
const TOGGLES = (on: string, off: string): { value: ToggleOp; label: string }[] => [
  { value: "on", label: on },
  { value: "off", label: off },
  { value: "toggle", label: "Switch" },
];
const COMPARES: { value: Compare; label: string }[] = [
  { value: "eq", label: "is" },
  { value: "ne", label: "is not" },
  { value: "gt", label: "is more than" },
  { value: "ge", label: "is at least" },
  { value: "lt", label: "is less than" },
  { value: "le", label: "is at most" },
  { value: "contains", label: "contains" },
];

let uid = 0;
const fid = (p: string) => `${p}-${++uid}`;

function Block({ title, children, actions }: { title: string; children: ReactNode; actions?: ReactNode }) {
  return (
    <section className="rounded-md border border-line p-3">
      <div className="mb-2 flex items-center justify-between">
        <h3 className="text-xs font-semibold uppercase tracking-wide text-muted">{title}</h3>
        {actions}
      </div>
      <div className="space-y-3">{children}</div>
    </section>
  );
}

function SceneSelect({ id, label, value, onChange, scenes, any }: { id: string; label: string; value: string; onChange: (v: string) => void; scenes: Scene[]; any?: string }) {
  const opts = scenes.map((s) => ({ value: s.id, label: s.name }));
  if (value && !opts.some((o) => o.value === value)) opts.unshift({ value, label: "(deleted scene)" });
  return (
    <Field label={label} htmlFor={id}>
      <Select id={id} value={value} onChange={(e) => onChange(e.target.value)} options={[...(any ? [{ value: "", label: any }] : value ? [] : [{ value: "", label: "Choose a scene…" }]), ...opts]} />
    </Field>
  );
}

function ItemSelect({ value, onChange, scene, audioOnly, mixer = [] }: { value: string; onChange: (v: string) => void; scene: Scene | undefined; audioOnly?: boolean; mixer?: SceneItem[] }) {
  const id = fid("item");
  const items = (scene?.items ?? []).filter((i) => !audioOnly || ["microphone", "desktopAudio", "applicationAudio", "mediaFile", "browser"].includes(i.source.kind));
  return (
    <Field label="Source" htmlFor={id} hint={scene && items.length + mixer.length === 0 ? (audioOnly ? "This scene has no sources with sound." : "This scene has no sources.") : undefined}>
      <Select id={id} value={value} onChange={(e) => onChange(e.target.value)} options={[{ value: "", label: "Choose a source…" }, ...mixer.map((i) => ({ value: i.id, label: `${i.name} (every scene)` })), ...[...items].reverse().map((i) => ({ value: i.id, label: i.name }))]} />
    </Field>
  );
}

function WidgetSelect({ overlayId, widgetId, onChange, overlays, goalsOnly, alertsOnly }: { overlayId: string; widgetId: string; onChange: (o: string, w: string) => void; overlays: Overlay[]; goalsOnly?: boolean; alertsOnly?: boolean }) {
  const oid = fid("ov");
  const wid = fid("w");
  const o = overlays.find((x) => x.id === overlayId);
  const widgets = (o?.widgets ?? []).filter((w) => (!goalsOnly || w.kind.type === "goal") && (!alertsOnly || w.kind.type === "alerts"));
  return (
    <div className="grid grid-cols-2 gap-2">
      <Field label="Overlay" htmlFor={oid}>
        <Select id={oid} value={overlayId} onChange={(e) => onChange(e.target.value, "")} options={[{ value: "", label: "Choose…" }, ...overlays.map((x) => ({ value: x.id, label: x.name }))]} />
      </Field>
      <Field label={goalsOnly ? "Goal" : "Widget"} htmlFor={wid} hint={o && widgets.length === 0 ? (goalsOnly ? "No goal widgets in this overlay." : alertsOnly ? "No Alerts widgets in this overlay." : "No widgets.") : undefined}>
        <Select id={wid} value={widgetId} onChange={(e) => onChange(overlayId, e.target.value)} options={[{ value: "", label: "Choose…" }, ...widgets.map((w) => ({ value: w.id, label: w.name }))]} />
      </Field>
    </div>
  );
}

type CatalogList = "actions" | "hotkeys" | "expressions" | "models";

/** Picks something from a connected app. A saved choice stays while the app is closed. */
function CatalogSelect({ service, list, label, id, value, name, byName, onChange }: { service: IntegrationId; list: CatalogList; label: string; id: string; value: string; name: string; byName?: boolean; onChange: (id: string, name: string) => void }) {
  const { backend, navigate } = useReadyApp();
  const [catalog, setCatalog] = useState<IntegrationCatalog | null>(null);
  const [error, setError] = useState<string | null>(null);
  const load = () =>
    backend.integrationCatalog(service).then(
      (c) => {
        setCatalog(c);
        setError(null);
      },
      (e) => setError(toBackendError(e).message),
    );
  useEffect(() => {
    void load();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend, service]);
  const items = (catalog?.[list] ?? []).map((i) => {
    const key = "file" in i ? i.file : byName ? i.name : i.id;
    return { value: key, label: "group" in i && i.group && i.group !== "None" ? `${i.group} › ${i.name}` : i.name, name: i.name };
  });
  const known = items.some((i) => i.value === value);
  const where = service === "streamerBot" ? "Streamer.bot" : "VTube Studio";
  return (
    <div className="space-y-2">
      <div className="flex items-end gap-1.5">
        <div className="min-w-0 flex-1">
          <Field label={label} htmlFor={id} hint={list === "hotkeys" || list === "expressions" ? (catalog?.model ? `From the model that is loaded now: ${catalog.model}.` : "From the model that is loaded in VTube Studio.") : undefined}>
            <Select
              id={id}
              value={value}
              onChange={(e) => onChange(e.target.value, items.find((i) => i.value === e.target.value)?.name ?? name)}
              options={[{ value: "", label: "Choose…" }, ...(value && !known ? [{ value, label: catalog ? `${name || value} (not found)` : name || value }] : []), ...items]}
            />
          </Field>
        </div>
        <Button size="sm" variant="ghost" icon={<RefreshCw size={14} />} aria-label={`Reload the ${label.toLowerCase()} list`} onClick={load} />
      </div>
      {error && (
        <p className="text-xs text-warning">
          {error}{" "}
          <button type="button" className="text-accent hover:underline" onClick={() => navigate("integrations")}>
            Set up {where}
          </button>
        </p>
      )}
    </div>
  );
}

/** Arguments for a Streamer.bot action: name → value. */
function ArgFields({ args, set }: { args: Record<string, string>; set: (a: Record<string, string>) => void }) {
  // Rows are kept apart from the saved object so a name can be typed.
  const [rows, setRows] = useState<[string, string][]>(() => Object.entries(args));
  const change = (next: [string, string][]) => {
    setRows(next);
    set(Object.fromEntries(next.filter(([k]) => k.trim()).map(([k, v]) => [k.trim(), v])));
  };
  return (
    <div className="space-y-1.5">
      <p className="text-xs text-muted">The action also gets %user%, %message%, %amount% and %platform% from the event.</p>
      {rows.map(([k, v], i) => (
        <div key={i} className="grid grid-cols-[1fr_2fr_auto] gap-1.5">
          <TextInput aria-label={`Argument ${i + 1} name`} placeholder="name" maxLength={60} value={k} onChange={(e) => change(rows.map((r, j) => (j === i ? [e.target.value, r[1]] : r)))} />
          <TextInput aria-label={`Argument ${i + 1} value`} placeholder="value or {placeholder}" maxLength={500} value={v} onChange={(e) => change(rows.map((r, j) => (j === i ? [r[0], e.target.value] : r)))} />
          <Button size="sm" variant="ghost" icon={<X size={13} />} aria-label={`Remove argument ${i + 1}`} onClick={() => change(rows.filter((_, j) => j !== i))} />
        </div>
      ))}
      <Button size="sm" disabled={rows.length >= 20} onClick={() => setRows([...rows, ["", ""]])}>
        + Argument
      </Button>
    </div>
  );
}

function SoundFields({ a, set }: { a: Extract<Action, { type: "playSound" }>; set: (a: Action) => void }) {
  const { backend } = useReadyApp();
  const id = fid("snd");
  return (
    <>
      <Field label="Sound file" htmlFor={id}>
        <div className="flex gap-1.5">
          <TextInput id={id} value={a.path} placeholder="MP3, WAV, OGG…" onChange={(e) => set({ ...a, path: e.target.value })} />
          <Button icon={<FolderOpen size={14} />} aria-label="Choose a sound file" onClick={() => backend.pickFile("sound").then((p) => p && set({ ...a, path: p }), () => {})} />
        </div>
      </Field>
      <div className="grid grid-cols-2 gap-2">
        <Field label={`Volume: ${a.volume}%`} htmlFor={`${id}v`}>
          <input id={`${id}v`} type="range" min={0} max={100} value={a.volume} onChange={(e) => set({ ...a, volume: Number(e.target.value) })} className="w-full accent-[var(--color-accent)]" />
        </Field>
        <Field label="Who hears it" htmlFor={`${id}o`}>
          <Select id={`${id}o`} value={a.output} onChange={(e) => set({ ...a, output: e.target.value as SoundOutput })} options={[{ value: "auto", label: "You and the stream" }, { value: "stream", label: "Only the stream" }, { value: "speakers", label: "Only your speakers" }]} />
        </Field>
      </div>
      {a.output === "speakers" && <p className="text-xs text-muted">If your scene captures desktop audio, the stream hears it too.</p>}
    </>
  );
}

function TriggerFields({ t, set, refs }: { t: Trigger; set: (t: Trigger) => void; refs: Refs }) {
  const a = fid("tr");
  const b = fid("tr");
  switch (t.type) {
    case "chatCommand":
      return (
        <div className="grid grid-cols-2 gap-2">
          <Field label="Command" htmlFor={a} hint="Works on every connected chat.">
            <TextInput id={a} value={t.command} placeholder="!brb" maxLength={31} onChange={(e) => set({ ...t, command: e.target.value })} />
          </Field>
          <Field label="Who can use it" htmlFor={b}>
            <Select id={b} value={t.minRole} onChange={(e) => set({ ...t, minRole: e.target.value as Role })} options={ROLES} />
          </Field>
        </div>
      );
    case "chatKeyword":
      return (
        <div className="grid grid-cols-2 gap-2">
          <Field label="Text" htmlFor={a}>
            <TextInput id={a} value={t.text} maxLength={100} onChange={(e) => set({ ...t, text: e.target.value })} />
          </Field>
          <Field label="From" htmlFor={b}>
            <Select id={b} value={t.minRole} onChange={(e) => set({ ...t, minRole: e.target.value as Role })} options={ROLES} />
          </Field>
        </div>
      );
    case "activity":
      return (
        <div className={t.kind === "crowdControl" ? "grid grid-cols-2 gap-2" : "grid grid-cols-3 gap-2"}>
          <Field label="Event" htmlFor={a}>
            <Select id={a} value={t.kind} onChange={(e) => set({ ...t, kind: e.target.value as ActivityKind, ...(e.target.value === "crowdControl" ? { minAmount: 0 } : {}) })} options={ALL_ACTIVITIES.map((k) => ({ value: k, label: ACTIVITY_LABELS[k] }))} />
          </Field>
          {t.kind !== "crowdControl" && (
            <Field label="At least (amount)" htmlFor={b} hint="Bits, viewers, months or money; 0 = any.">
              <TextInput id={b} type="number" min={0} value={t.minAmount} onChange={(e) => set({ ...t, minAmount: Math.max(0, Number(e.target.value) || 0) })} />
            </Field>
          )}
          <Field label={t.kind === "crowdControl" ? "Only the effect" : "Only if it contains"} htmlFor={`${a}c`} hint={t.kind === "crowdControl" ? "Part of its name; empty = any effect." : "In the amount or message; empty = any."}>
            <TextInput id={`${a}c`} value={t.contains ?? ""} maxLength={100} onChange={(e) => set({ ...t, contains: e.target.value })} />
          </Field>
        </div>
      );
    case "heartRate":
      return (
        <div className="grid grid-cols-2 items-end gap-2">
          <Segmented label="Direction" value={t.above ? "above" : "below"} onChange={(v) => set({ ...t, above: v === "above" })} options={[{ value: "above", label: "Reaches or passes" }, { value: "below", label: "Drops to" }]} />
          <Field label="Beats per minute" htmlFor={a} hint="Runs once each time; the rate must move back by 5 first.">
            <TextInput id={a} type="number" min={30} max={250} value={t.bpm} onChange={(e) => set({ ...t, bpm: Math.round(Number(e.target.value) || 0) })} />
          </Field>
        </div>
      );
    case "streamerBot":
      return (
        <div className="space-y-2">
          <Segmented label="Streamer.bot trigger" value={t.custom ? "custom" : "action"} onChange={(v) => set({ ...t, custom: v === "custom", name: "" })} options={[{ value: "action", label: "Runs an action" }, { value: "custom", label: "Sends a custom event" }]} />
          {t.custom ? (
            <Field label="Event name" htmlFor={a} hint="The event, name or type field of the JSON sent with CPH.WebsocketBroadcastJson; empty = any. Its fields work in steps as {payload.field}.">
              <TextInput id={a} value={t.name} maxLength={200} onChange={(e) => set({ ...t, name: e.target.value })} />
            </Field>
          ) : (
            <CatalogSelect service="streamerBot" list="actions" label="Action" id={a} value={t.name} name={t.name} byName onChange={(_id, name) => set({ ...t, name })} />
          )}
        </div>
      );
    case "sceneChanged":
      return <SceneSelect id={a} label="Scene" value={t.sceneId ?? ""} any="Any scene" scenes={refs.scenes} onChange={(v) => set({ ...t, sceneId: v || null })} />;
    case "hotkey":
      return (
        <Field label="Shortcut" htmlFor={a} hint="Modifiers and a key, e.g. CommandOrControl+Shift+B or Alt+F9. Works while a game has focus.">
          <TextInput id={a} value={t.accelerator} placeholder="CommandOrControl+Shift+B" onChange={(e) => set({ ...t, accelerator: e.target.value })} />
        </Field>
      );
    case "voiceCommand":
      return <VoicePhrases phrases={t.phrases} set={(phrases) => set({ ...t, phrases })} />;
    case "pluginEvent": {
      const options = refs.plugins.flatMap((p) => p.manifest.triggers.map((tr) => ({ value: pluginKey(p.manifest.id, tr.id), label: `${p.manifest.name}: ${tr.label}` })));
      const current = refs.plugins.find((p) => p.manifest.id === t.pluginId)?.manifest.triggers.find((tr) => tr.id === t.event);
      if (options.length === 0 && !t.pluginId) return <p className="text-xs text-muted">No installed plugin reports events yet. Install one under Plugins (try Dice roller or Chat poll).</p>;
      const known = options.some((o) => o.value === pluginKey(t.pluginId, t.event));
      return (
        <Field label="Event" htmlFor={a} hint={current?.fields.length ? `Use in steps: ${current.fields.map((f) => `{payload.${f}}`).join(", ")}` : undefined}>
          <Select
            id={a}
            value={pluginKey(t.pluginId, t.event)}
            onChange={(e) => {
              const [pluginId, event] = e.target.value.split("::");
              set({ ...t, pluginId, event });
            }}
            options={[{ value: "::", label: "Choose an event…", disabled: true }, ...options, ...(known || !t.pluginId ? [] : [{ value: pluginKey(t.pluginId, t.event), label: `${t.event} (plugin not installed)` }])]}
          />
        </Field>
      );
    }
    case "interval":
      return (
        <div className="grid grid-cols-2 items-end gap-2">
          <Field label="Every (minutes)" htmlFor={a}>
            <TextInput id={a} type="number" min={1} max={1440} value={t.minutes} onChange={(e) => set({ ...t, minutes: Math.round(Number(e.target.value) || 1) })} />
          </Field>
          <Toggle label="Only while live" checked={t.onlyWhenLive} onChange={(onlyWhenLive) => set({ ...t, onlyWhenLive })} />
        </div>
      );
    default:
      return null;
  }
}

function ConditionFields({ c, set, refs }: { c: Condition; set: (c: Condition) => void; refs: Refs }) {
  const a = fid("c");
  const b = fid("c");
  switch (c.type) {
    case "live":
      return <Segmented label="Live" value={c.live ? "yes" : "no"} onChange={(v) => set({ ...c, live: v === "yes" })} options={[{ value: "yes", label: "While live" }, { value: "no", label: "While offline" }]} />;
    case "scene":
      return (
        <div className="grid grid-cols-2 items-end gap-2">
          <Segmented label="Scene is" value={c.is ? "is" : "not"} onChange={(v) => set({ ...c, is: v === "is" })} options={[{ value: "is", label: "Scene is" }, { value: "not", label: "Scene isn't" }]} />
          <SceneSelect id={a} label="Scene" value={c.sceneId} scenes={refs.scenes} onChange={(sceneId) => set({ ...c, sceneId })} />
        </div>
      );
    case "variable":
      return (
        <div className="grid grid-cols-3 gap-2">
          <Field label="Variable" htmlFor={a}>
            <TextInput id={a} value={c.name} placeholder="deaths" maxLength={40} onChange={(e) => set({ ...c, name: e.target.value })} />
          </Field>
          <Field label="Comparison" htmlFor={b}>
            <Select id={b} value={c.op} onChange={(e) => set({ ...c, op: e.target.value as Compare })} options={COMPARES} />
          </Field>
          <Field label="Value" htmlFor={`${a}v`}>
            <TextInput id={`${a}v`} value={c.value} maxLength={200} onChange={(e) => set({ ...c, value: e.target.value })} />
          </Field>
        </div>
      );
    case "timeBetween":
      return (
        <div className="grid grid-cols-2 gap-2">
          <Field label="From" htmlFor={a}>
            <TextInput id={a} type="time" value={c.from} onChange={(e) => set({ ...c, from: e.target.value })} />
          </Field>
          <Field label="To" htmlFor={b}>
            <TextInput id={b} type="time" value={c.to} onChange={(e) => set({ ...c, to: e.target.value })} />
          </Field>
        </div>
      );
    case "platform":
      return (
        <Field label="Platform" htmlFor={a}>
          <Select id={a} value={c.platform} onChange={(e) => set({ ...c, platform: e.target.value })} options={PLATFORMS} />
        </Field>
      );
    case "heartRate":
      return (
        <div className="grid grid-cols-2 gap-2">
          <Field label="Heart rate" htmlFor={a}>
            <Select id={a} value={c.op} onChange={(e) => set({ ...c, op: e.target.value as Compare })} options={COMPARES.filter((o) => o.value !== "contains")} />
          </Field>
          <Field label="Beats per minute" htmlFor={b}>
            <TextInput id={b} type="number" min={30} max={250} value={c.bpm} onChange={(e) => set({ ...c, bpm: Math.round(Number(e.target.value) || 0) })} />
          </Field>
        </div>
      );
  }
}

function ActionFields({ a, set, refs }: { a: Action; set: (a: Action) => void; refs: Refs }) {
  const x = fid("a");
  const y = fid("a");
  const scene = "sceneId" in a ? refs.scenes.find((s) => s.id === a.sceneId) : undefined;
  switch (a.type) {
    case "switchScene":
      return <SceneSelect id={x} label="Scene" value={a.sceneId} scenes={refs.scenes} onChange={(sceneId) => set({ ...a, sceneId })} />;
    case "sourceVisibility":
    case "sourceMute": {
      const mute = a.type === "sourceMute";
      return (
        <>
          <div className="grid grid-cols-2 gap-2">
            <SceneSelect id={x} label="Scene" value={a.sceneId} scenes={refs.scenes} onChange={(sceneId) => set({ ...a, sceneId, itemId: "" })} />
            <ItemSelect value={a.itemId} scene={scene} audioOnly={mute} mixer={mute ? refs.mixer : []} onChange={(itemId) => set({ ...a, itemId })} />
          </div>
          {a.type === "sourceMute" ? (
            <Segmented label="Mute" value={a.muted} onChange={(muted) => set({ ...a, muted })} options={TOGGLES("Mute", "Unmute")} />
          ) : (
            <Segmented label="Visibility" value={a.visible} onChange={(visible) => set({ ...a, visible })} options={TOGGLES("Show", "Hide")} />
          )}
        </>
      );
    }
    case "widgetVisibility":
      return (
        <>
          <WidgetSelect overlayId={a.overlayId} widgetId={a.widgetId} overlays={refs.overlays} onChange={(overlayId, widgetId) => set({ ...a, overlayId, widgetId })} />
          <Segmented label="Visibility" value={a.visible} onChange={(visible) => set({ ...a, visible })} options={TOGGLES("Show", "Hide")} />
        </>
      );
    case "adjustGoal":
      return (
        <>
          <WidgetSelect goalsOnly overlayId={a.overlayId} widgetId={a.widgetId} overlays={refs.overlays} onChange={(overlayId, widgetId) => set({ ...a, overlayId, widgetId })} />
          <div className="grid grid-cols-2 items-end gap-2">
            <Segmented label="Change" value={a.op} onChange={(op) => set({ ...a, op })} options={[{ value: "add", label: "Add" }, { value: "set", label: "Set to" }]} />
            <Field label="Amount" htmlFor={x} hint="A number, or {number} for the event's amount.">
              <TextInput id={x} value={a.amount} maxLength={100} onChange={(e) => set({ ...a, amount: e.target.value })} />
            </Field>
          </div>
        </>
      );
    case "sendChat":
      return (
        <div className="grid grid-cols-[1fr_10rem] gap-2">
          <Field label="Message" htmlFor={x} hint={PLACEHOLDER_HELP}>
            <TextInput id={x} value={a.text} maxLength={500} onChange={(e) => set({ ...a, text: e.target.value })} />
          </Field>
          <Field label="Send to" htmlFor={y}>
            <Select id={y} value={a.platform ?? ""} onChange={(e) => set({ ...a, platform: e.target.value || null })} options={[{ value: "", label: "Where it came from" }, ...PLATFORMS]} />
          </Field>
        </div>
      );
    case "wait":
      return (
        <Field label="Seconds" htmlFor={x}>
          <TextInput id={x} type="number" min={0.1} max={600} step={0.5} value={a.seconds} onChange={(e) => set({ ...a, seconds: Number(e.target.value) || 0 })} />
        </Field>
      );
    case "setVariable":
      return (
        <div className="grid grid-cols-3 items-end gap-2">
          <Field label="Variable" htmlFor={x}>
            <TextInput id={x} value={a.name} placeholder="deaths" maxLength={40} onChange={(e) => set({ ...a, name: e.target.value })} />
          </Field>
          <Segmented label="Change" value={a.op} onChange={(op) => set({ ...a, op })} options={[{ value: "set", label: "Set to" }, { value: "add", label: "Add" }]} />
          <Field label="Value" htmlFor={y}>
            <TextInput id={y} value={a.value} maxLength={200} onChange={(e) => set({ ...a, value: e.target.value })} />
          </Field>
        </div>
      );
    case "showAlert":
      return (
        <>
          <WidgetSelect alertsOnly overlayId={a.overlayId} widgetId={a.widgetId} overlays={refs.overlays} onChange={(overlayId, widgetId) => set({ ...a, overlayId, widgetId })} />
          <Field label="Text" htmlFor={x} hint={PLACEHOLDER_HELP}>
            <TextInput id={x} value={a.text} maxLength={300} onChange={(e) => set({ ...a, text: e.target.value })} />
          </Field>
        </>
      );
    case "playSound":
      return <SoundFields a={a} set={set} />;
    case "streamerBotAction":
      return (
        <>
          <CatalogSelect service="streamerBot" list="actions" label="Action" id={x} value={a.actionId} name={a.name} onChange={(actionId, name) => set({ ...a, actionId, name })} />
          <ArgFields args={a.args} set={(args) => set({ ...a, args })} />
        </>
      );
    case "vtubeHotkey":
      return <CatalogSelect service="vtubeStudio" list="hotkeys" label="Hotkey" id={x} value={a.hotkeyId} name={a.name} onChange={(hotkeyId, name) => set({ ...a, hotkeyId, name })} />;
    case "vtubeModel":
      return <CatalogSelect service="vtubeStudio" list="models" label="Model" id={x} value={a.modelId} name={a.name} onChange={(modelId, name) => set({ ...a, modelId, name })} />;
    case "vtubeExpression":
      return (
        <>
          <CatalogSelect service="vtubeStudio" list="expressions" label="Expression" id={x} value={a.file} name={a.file.replace(/\.exp3\.json$/, "")} onChange={(file) => set({ ...a, file })} />
          <Segmented label="Expression state" value={a.active} onChange={(active) => set({ ...a, active })} options={TOGGLES("Turn on", "Turn off")} />
        </>
      );
    case "discordMessage":
      return (
        <>
          <Field label="Message" htmlFor={x} hint={PLACEHOLDER_HELP}>
            <TextArea id={x} rows={2} value={a.text} maxLength={1800} onChange={(e) => set({ ...a, text: e.target.value })} />
          </Field>
          <Toggle label="Let mentions notify people" description="@everyone and roles ping only when this is on. Leave it off for text that viewers can influence." checked={a.mentions} onChange={(mentions) => set({ ...a, mentions })} />
        </>
      );
    case "startStream":
      return <p className="text-xs text-muted">Starts every destination that is switched on, like the Go Live button.</p>;
    case "pluginAction": {
      const options = refs.plugins.flatMap((p) => p.manifest.actions.map((ac) => ({ value: pluginKey(p.manifest.id, ac.id), label: `${p.manifest.name}: ${ac.label}` })));
      const plugin = refs.plugins.find((p) => p.manifest.id === a.pluginId);
      const def = plugin?.manifest.actions.find((ac) => ac.id === a.action);
      if (options.length === 0 && !a.pluginId) return <p className="text-xs text-muted">No installed plugin adds steps yet. Install one under Plugins.</p>;
      return (
        <div className="space-y-2">
          <Field label="Step" htmlFor={x} hint={def?.description || undefined}>
            <Select
              id={x}
              value={pluginKey(a.pluginId, a.action)}
              onChange={(e) => {
                const [pluginId, action] = e.target.value.split("::");
                set({ ...a, pluginId, action, params: {} });
              }}
              options={[{ value: "::", label: "Choose a plugin step…", disabled: true }, ...options, ...(def || !a.pluginId ? [] : [{ value: pluginKey(a.pluginId, a.action), label: `${a.action} (plugin not installed)` }])]}
            />
          </Field>
          {def && <PluginParams fields={def.params} params={a.params} set={(params) => set({ ...a, params })} />}
        </div>
      );
    }
    default:
      return null;
  }
}

function move<T>(list: T[], i: number, by: number): T[] {
  const j = i + by;
  if (j < 0 || j >= list.length) return list;
  const out = [...list];
  [out[i], out[j]] = [out[j], out[i]];
  return out;
}

/** Phrases for a Voice command, with a live check against the voice model. */
function VoicePhrases({ phrases, set }: { phrases: string[]; set: (p: string[]) => void }) {
  const { backend } = useReadyApp();
  const [voice, setVoice] = useState<VoiceOverview | null>(null);
  const [problems, setProblems] = useState<string[]>([]);
  useEffect(() => {
    backend.getVoice().then(setVoice, () => setVoice(null));
  }, [backend]);
  const key = phrases.join("\n");
  useEffect(() => {
    const list = phrases.filter((p) => p.trim());
    if (list.length === 0) {
      setProblems([]);
      return;
    }
    const t = setTimeout(() => {
      backend.checkVoicePhrases(list).then(setProblems, () => setProblems([]));
    }, 300);
    return () => clearTimeout(t);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [backend, key]);
  const s = voice?.settings;
  const wake = s?.mode === "wakeWord" ? s.wakeWord.trim().toLowerCase() : "";
  const first = phrases.find((p) => p.trim())?.trim().toLowerCase().replace("{number}", "one");
  return (
    <div className="space-y-2">
      {phrases.map((p, i) => {
        const id = `voice-phrase-${i}`;
        return (
          <div key={i} className="flex items-end gap-2">
            <div className="flex-1">
              <Field label={i === 0 ? "Phrase" : `Or say`} htmlFor={id}>
                <TextInput id={id} value={p} maxLength={120} placeholder="death counter add {number}" onChange={(e) => set(phrases.map((x, j) => (j === i ? e.target.value : x)))} />
              </Field>
            </div>
            {phrases.length > 1 && (
              <Button variant="ghost" size="sm" icon={<X size={14} />} aria-label={`Remove phrase ${i + 1}`} onClick={() => set(phrases.filter((_, j) => j !== i))} />
            )}
          </div>
        );
      })}
      <div className="flex items-center justify-between gap-2">
        <p className="text-xs text-muted">Use {"{number}"} for a spoken number from 0 to 100 ("add twenty three" → 23); use it in steps as {"{number}"}.</p>
        <Button variant="secondary" size="sm" disabled={phrases.length >= 8} onClick={() => set([...phrases, ""])}>
          + Another way to say it
        </Button>
      </div>
      {first && s && (
        <p className="text-xs text-muted">
          {s.mode === "pushToTalk" ? `Hold ${s.pushToTalk} and say` : "Say"}: <span className="font-medium text-fg">"{wake ? `${wake}, ` : ""}{first}"</span>
        </p>
      )}
      {problems.length > 0 && (
        <Notice tone="warning" title="Some words can't be heard">
          <ul className="list-disc pl-4">
            {problems.map((m) => (
              <li key={m}>{m}</li>
            ))}
          </ul>
        </Notice>
      )}
      {voice && !voice.settings.enabled && <Notice tone="info" title="Voice commands are off">Turn them on under Voice on this page.</Notice>}
    </div>
  );
}

function WebhookPanel({ workflowId }: { workflowId: string }) {
  const { backend } = useReadyApp();
  const [info, setInfo] = useState<WebhookInfo | null>(null);
  const [show, setShow] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const load = (regenerate: boolean) =>
    backend
      .workflowWebhook(workflowId, regenerate)
      .then(setInfo)
      .catch((e) => setError(toBackendError(e).message));
  useEffect(() => {
    void load(false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [workflowId]);
  if (error) return <Notice tone="danger" title="Webhook unavailable">{error}</Notice>;
  if (!info) return null;
  return (
    <div className="space-y-2 text-xs">
      <Field label="Address" htmlFor="wh-url">
        <TextInput id="wh-url" readOnly className="font-mono text-xs" value={info.url ?? "Starts with Rogue Studio's local server…"} />
      </Field>
      <Field label="Secret" htmlFor="wh-secret">
        <div className="flex gap-2">
          <TextInput id="wh-secret" readOnly className="font-mono text-xs" type={show ? "text" : "password"} value={info.secret} />
          <Button size="sm" variant="ghost" icon={<Eye size={14} />} aria-label={show ? "Hide secret" : "Show secret"} onClick={() => setShow(!show)} />
          <Button size="sm" variant="ghost" icon={<Copy size={14} />} aria-label="Copy secret" onClick={() => navigator.clipboard.writeText(info.secret).catch(() => {})} />
          <Button size="sm" variant="ghost" icon={<RefreshCw size={14} />} aria-label="New secret" onClick={() => load(true)} />
        </div>
      </Field>
      <p className="text-muted">
        Send a POST with a JSON body and two headers: <code>X-Rogue-Timestamp</code> (Unix seconds) and <code>X-Rogue-Signature: sha256=</code>HMAC-SHA256 of <code>timestamp + "." + body</code> with the secret, in hex. Requests older than 5 minutes or sent twice are refused. Only programs on this computer can reach it. Use body fields in steps as <code>{"{payload.field}"}</code>.
      </p>
    </div>
  );
}

export function WorkflowEditor({ workflow, refs, running, onSave, onDelete, onRun, hotkeyUnavailable }: {
  workflow: Workflow;
  refs: Refs;
  running: boolean;
  onSave: (input: WorkflowInput) => Promise<void>;
  onDelete: () => void;
  onRun: () => Promise<void>;
  hotkeyUnavailable: boolean;
}) {
  const [w, setW] = useState<WorkflowInput>(() => ({ name: workflow.name, enabled: workflow.enabled, trigger: workflow.trigger, conditions: workflow.conditions, actions: workflow.actions, cooldownSecs: workflow.cooldownSecs }));
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [busy, setBusy] = useState(false);
  const dirty = JSON.stringify(w) !== JSON.stringify({ name: workflow.name, enabled: workflow.enabled, trigger: workflow.trigger, conditions: workflow.conditions, actions: workflow.actions, cooldownSecs: workflow.cooldownSecs });
  const firstScene = refs.scenes[0]?.id ?? "";
  const triggerMeta = TRIGGERS.find((t) => t.type === w.trigger.type);

  async function save() {
    setBusy(true);
    setError(null);
    try {
      await onSave(w);
      setSaved(true);
      setTimeout(() => setSaved(false), 1500);
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="space-y-3">
      <div className="grid grid-cols-[1fr_auto] items-end gap-3">
        <Field label="Name" htmlFor="wf-name">
          <TextInput id="wf-name" value={w.name} maxLength={80} onChange={(e) => setW({ ...w, name: e.target.value })} />
        </Field>
        <Toggle label="On" checked={w.enabled} onChange={(enabled) => setW({ ...w, enabled })} />
      </div>

      <Block title="When">
        <Field label="Trigger" htmlFor="wf-trigger" hint={triggerMeta?.hint || undefined}>
          <Select id="wf-trigger" value={w.trigger.type} onChange={(e) => setW({ ...w, trigger: defaultTrigger(e.target.value as Trigger["type"]) })} options={TRIGGERS.map((t) => ({ value: t.type, label: t.label }))} />
        </Field>
        <TriggerFields t={w.trigger} refs={refs} set={(trigger) => setW({ ...w, trigger })} />
        {w.trigger.type === "hotkey" && hotkeyUnavailable && !dirty && <Notice tone="warning" title="Hotkey not available">Another app is using this shortcut. Choose a different one.</Notice>}
        {w.trigger.type === "webhook" && (dirty && workflow.trigger.type !== "webhook" ? <p className="text-xs text-muted">Save to get the webhook address and secret.</p> : <WebhookPanel workflowId={workflow.id} />)}
      </Block>

      <Block
        title="Only if"
        actions={
          <Select
            aria-label="Add condition"
            className="h-7 w-44 text-xs"
            value=""
            onChange={(e) => e.target.value && setW({ ...w, conditions: [...w.conditions, defaultCondition(e.target.value as Condition["type"], firstScene)] })}
            options={[{ value: "", label: "+ Add condition" }, ...CONDITIONS.map((c) => ({ value: c.type, label: c.label }))]}
          />
        }
      >
        {w.conditions.length === 0 && <p className="text-xs text-muted">Always (no conditions).</p>}
        {w.conditions.map((c, i) => (
          <div key={i} className="flex items-start gap-2 rounded border border-line p-2" aria-label={`Condition ${i + 1}`} role="group">
            <div className="min-w-0 flex-1">
              <ConditionFields c={c} refs={refs} set={(nc) => setW({ ...w, conditions: w.conditions.map((x, j) => (j === i ? nc : x)) })} />
            </div>
            <Button size="sm" variant="ghost" icon={<X size={14} />} aria-label={`Remove condition ${i + 1}`} onClick={() => setW({ ...w, conditions: w.conditions.filter((_, j) => j !== i) })} />
          </div>
        ))}
      </Block>

      <Block
        title="Do"
        actions={
          <Select
            aria-label="Add step"
            className="h-7 w-48 text-xs"
            value=""
            onChange={(e) => e.target.value && setW({ ...w, actions: [...w.actions, defaultAction(e.target.value as Action["type"], firstScene)] })}
            options={[{ value: "", label: "+ Add step" }, ...ACTIONS.map((a) => ({ value: a.type, label: a.label }))]}
          />
        }
      >
        {w.actions.length === 0 && <p className="text-xs text-muted">No steps yet: add one with "+ Add step".</p>}
        {w.actions.map((a, i) => (
          <div key={i} className="rounded border border-line p-2" role="group" aria-label={`Step ${i + 1}`}>
            <div className="mb-2 flex items-center gap-1">
              <span className="flex-1 text-xs font-medium">
                {i + 1}. {ACTIONS.find((x) => x.type === a.type)?.label}
              </span>
              <Button size="sm" variant="ghost" icon={<ArrowUp size={13} />} aria-label={`Move step ${i + 1} up`} disabled={i === 0} onClick={() => setW({ ...w, actions: move(w.actions, i, -1) })} />
              <Button size="sm" variant="ghost" icon={<ArrowDown size={13} />} aria-label={`Move step ${i + 1} down`} disabled={i === w.actions.length - 1} onClick={() => setW({ ...w, actions: move(w.actions, i, 1) })} />
              <Button size="sm" variant="ghost" icon={<X size={13} />} aria-label={`Remove step ${i + 1}`} onClick={() => setW({ ...w, actions: w.actions.filter((_, j) => j !== i) })} />
            </div>
            <ActionFields a={a} refs={refs} set={(na) => setW({ ...w, actions: w.actions.map((x, j) => (j === i ? na : x)) })} />
          </div>
        ))}
      </Block>

      <div className="grid grid-cols-2 gap-3">
        <Field label="Cooldown (seconds)" htmlFor="wf-cooldown" hint="Ignore new triggers for this long after a run.">
          <TextInput id="wf-cooldown" type="number" min={0} max={86400} value={w.cooldownSecs} onChange={(e) => setW({ ...w, cooldownSecs: Math.max(0, Math.round(Number(e.target.value) || 0)) })} />
        </Field>
      </div>
      {error && <Notice tone="danger" title="Not saved">{error}</Notice>}
      <div className="flex flex-wrap items-center gap-2">
        <Button variant="primary" busy={busy} disabled={!dirty} onClick={save}>
          {saved ? "Saved" : "Save"}
        </Button>
        <Button icon={<Play size={14} />} disabled={dirty || running} title={dirty ? "Save first" : undefined} onClick={() => onRun().catch((e) => setError(toBackendError(e).message))}>
          {running ? "Running…" : "Run now"}
        </Button>
        <Button variant="danger" icon={<Trash2 size={14} />} onClick={onDelete}>
          Delete
        </Button>
        {dirty && <span className="text-xs text-muted">Unsaved changes</span>}
      </div>
      <p className="text-xs text-muted">Run now ignores the trigger, conditions and cooldown. Safeguards always apply: at most 20 runs a minute per workflow, no workflow triggering itself, chains of at most 3 workflows.</p>
    </div>
  );
}

