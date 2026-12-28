import { FolderOpen } from "lucide-react";
import { useId, useState, type ReactNode } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Field, Segmented, Select, TextArea, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { ActivityKind, Rgba, TextStyle, Widget, WidgetKind } from "../../lib/types";
import { ACTIVITY_LABELS, ALL_ACTIVITIES, DEFAULT_TEMPLATES, localDateTime, rgbaAlpha, rgbaToHex, toRgba, typeLabel } from "./widgets";

type Patch = (w: Widget) => Widget;

function Num({ label, value, onChange, min, max, step = 1, suffix }: { label: string; value: number; onChange: (n: number) => void; min?: number; max?: number; step?: number; suffix?: string }) {
  const id = useId();
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id} className="text-[11px] text-muted">
        {label}
        {suffix && ` (${suffix})`}
      </label>
      <TextInput
        id={id}
        type="number"
        min={min}
        max={max}
        step={step}
        className="h-8 w-full font-mono text-xs"
        value={Number.isFinite(value) ? value : ""}
        onChange={(e) => {
          const n = Number(e.target.value);
          if (e.target.value !== "" && Number.isFinite(n)) onChange(n);
        }}
      />
    </div>
  );
}

export function ColorField({ label, value, onChange }: { label: string; value: Rgba; onChange: (c: Rgba) => void }) {
  const id = useId();
  const alpha = Math.round((rgbaAlpha(value) / 255) * 100);
  return (
    <div className="flex flex-col gap-1">
      <label htmlFor={id} className="text-[11px] text-muted">{label}</label>
      <div className="flex items-center gap-2">
        <input id={id} type="color" value={rgbaToHex(value)} onChange={(e) => onChange(toRgba(e.target.value, rgbaAlpha(value) || 255))} className="h-8 w-12 shrink-0 rounded border border-line-strong bg-bg" />
        <TextInput
          aria-label={`${label} opacity`}
          type="number"
          min={0}
          max={100}
          className="h-8 w-16 font-mono text-xs"
          value={alpha}
          onChange={(e) => onChange(toRgba(rgbaToHex(value), (Math.min(100, Math.max(0, Number(e.target.value) || 0)) / 100) * 255))}
        />
        <span className="text-[11px] text-muted">%</span>
      </div>
    </div>
  );
}

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section className="space-y-3 border-t border-line pt-3">
      <h3 className="text-xs font-semibold uppercase tracking-wide text-muted">{title}</h3>
      {children}
    </section>
  );
}

function StyleFields({ value, onChange, fonts }: { value: TextStyle; onChange: (s: TextStyle) => void; fonts: string[] }) {
  const set = (p: Partial<TextStyle>) => onChange({ ...value, ...p });
  const fontOptions = [{ value: "", label: "Inter (built in)" }, ...fonts.filter((f) => f !== "Inter").map((f) => ({ value: f, label: f }))];
  if (value.font && !fontOptions.some((o) => o.value === value.font)) fontOptions.push({ value: value.font, label: `${value.font} (not installed)` });
  return (
    <Section title="Text">
      <Field label="Font" htmlFor="ov-font" hint={fonts.length === 0 ? "Installed fonts appear here once Rogue Studio has scanned them." : undefined}>
        <Select id="ov-font" value={value.font} onChange={(e) => set({ font: e.target.value })} options={fontOptions} />
      </Field>
      <div className="grid grid-cols-2 gap-2">
        <Num label="Size" suffix="px" min={4} max={400} value={value.size} onChange={(size) => set({ size })} />
        <ColorField label="Colour" value={value.color} onChange={(color) => set({ color })} />
      </div>
      <Segmented label="Alignment" value={value.align} onChange={(align) => set({ align })} options={[{ value: "left", label: "Left" }, { value: "center", label: "Centre" }, { value: "right", label: "Right" }]} />
      <div className="grid grid-cols-2 gap-x-3">
        <Toggle label="Bold" checked={value.bold} onChange={(bold) => set({ bold })} />
        <Toggle label="Italic" checked={value.italic} onChange={(italic) => set({ italic })} />
        <Toggle label="Shadow" checked={value.shadow} onChange={(shadow) => set({ shadow })} />
        <Toggle label="Outline" checked={rgbaAlpha(value.outline) > 0} onChange={(on) => set({ outline: on ? 0x000000ff : 0 })} />
      </div>
      {rgbaAlpha(value.outline) > 0 && <ColorField label="Outline colour" value={value.outline} onChange={(outline) => set({ outline })} />}
    </Section>
  );
}

function FilePicker({ label, value, kind, onChange, hint }: { label: string; value: string; kind: "image" | "text"; onChange: (p: string) => void; hint?: string }) {
  const { backend } = useReadyApp();
  const id = useId();
  const [error, setError] = useState<string | null>(null);
  return (
    <Field label={label} htmlFor={id} hint={hint} error={error ?? undefined}>
      <div className="flex gap-2">
        <TextInput id={id} value={value} placeholder={kind === "image" ? "C:\\Users\\you\\Pictures\\logo.png" : "C:\\Users\\you\\Music\\now-playing.txt"} onChange={(e) => onChange(e.target.value)} />
        <Button
          size="sm"
          variant="secondary"
          icon={<FolderOpen size={14} />}
          aria-label={`Choose ${label.toLowerCase()}`}
          onClick={async () => {
            setError(null);
            try {
              const p = await backend.pickFile(kind);
              if (p) onChange(p);
            } catch (e) {
              setError(toBackendError(e).message);
            }
          }}
        >
          Browse
        </Button>
      </div>
    </Field>
  );
}

function Kinds({ value, onChange }: { value: ActivityKind[]; onChange: (k: ActivityKind[]) => void }) {
  return (
    <fieldset className="space-y-1">
      <legend className="mb-1 text-[11px] text-muted">Show</legend>
      {ALL_ACTIVITIES.map((k) => (
        <label key={k} className="flex items-center gap-2 text-xs">
          <input type="checkbox" checked={value.includes(k)} onChange={(e) => onChange(e.target.checked ? [...value, k] : value.filter((x) => x !== k))} />
          {ACTIVITY_LABELS[k]}
        </label>
      ))}
    </fieldset>
  );
}

function KindFields({ kind, set, fonts }: { kind: WidgetKind; set: (k: WidgetKind) => void; fonts: string[] }) {
  switch (kind.type) {
    case "text":
      return (
        <>
          <Field label="Text" htmlFor="ov-text" hint="Values: {var.NAME} (e.g. Deaths: {var.deaths}), {heartRate}, {charityRaised}, {charityGoal}">
            <TextArea id="ov-text" rows={3} value={kind.text} maxLength={2000} onChange={(e) => set({ ...kind, text: e.target.value })} />
          </Field>
          <div className="grid grid-cols-2 gap-2">
            <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
            <Num label="Padding" suffix="px" min={0} max={200} value={kind.padding} onChange={(padding) => set({ ...kind, padding })} />
          </div>
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "image":
      return (
        <>
          <FilePicker label="Image" kind="image" value={kind.path} onChange={(path) => set({ ...kind, path })} hint="Changes to the file show up automatically." />
          <Segmented label="Fit" value={kind.fit} onChange={(fit) => set({ ...kind, fit })} options={[{ value: "contain", label: "Fit" }, { value: "cover", label: "Fill" }, { value: "stretch", label: "Stretch" }]} />
        </>
      );
    case "shape":
      return (
        <div className="grid grid-cols-2 gap-2">
          <ColorField label="Fill" value={kind.fill} onChange={(fill) => set({ ...kind, fill })} />
          <Num label="Corner radius" suffix="px" min={0} max={2000} value={kind.radius} onChange={(radius) => set({ ...kind, radius })} />
          <ColorField label="Border" value={kind.borderColor} onChange={(borderColor) => set({ ...kind, borderColor })} />
          <Num label="Border width" suffix="px" min={0} max={200} value={kind.borderWidth} onChange={(borderWidth) => set({ ...kind, borderWidth })} />
        </div>
      );
    case "chatBox":
      return (
        <>
          <div className="grid grid-cols-2 gap-2">
            <Num label="Messages shown" min={1} max={50} value={kind.maxLines} onChange={(maxLines) => set({ ...kind, maxLines })} />
            <Num label="Hide after" suffix="s, 0 = never" min={0} max={3600} value={kind.hideAfterSecs} onChange={(hideAfterSecs) => set({ ...kind, hideAfterSecs })} />
            <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
            <Num label="Padding" suffix="px" min={0} max={200} value={kind.padding} onChange={(padding) => set({ ...kind, padding })} />
          </div>
          <Toggle label="Show platform colour dot" checked={kind.showPlatform} onChange={(showPlatform) => set({ ...kind, showPlatform })} />
          <Toggle label="Hide commands (messages starting with !)" checked={kind.hideCommands} onChange={(hideCommands) => set({ ...kind, hideCommands })} />
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "alerts":
      return (
        <>
          <div className="grid grid-cols-2 gap-2">
            <Num label="Show for" suffix="s" min={1} max={60} value={kind.durationSecs} onChange={(durationSecs) => set({ ...kind, durationSecs })} />
            <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
          </div>
          <FilePicker label="Image (optional)" kind="image" value={kind.imagePath} onChange={(imagePath) => set({ ...kind, imagePath })} />
          <Kinds value={kind.kinds} onChange={(kinds) => set({ ...kind, kinds })} />
          <Section title="Alert text">
            <p className="text-[11px] text-muted">Use {"{user}"}, {"{amount}"} and {"{message}"}. Empty uses the text shown.</p>
            {kind.kinds.map((k) => (
              <Field key={k} label={ACTIVITY_LABELS[k]} htmlFor={`ov-tpl-${k}`}>
                <TextInput
                  id={`ov-tpl-${k}`}
                  value={kind.templates[k] ?? ""}
                  maxLength={300}
                  placeholder={DEFAULT_TEMPLATES[k]}
                  onChange={(e) => {
                    const templates = { ...kind.templates };
                    if (e.target.value) templates[k] = e.target.value;
                    else delete templates[k];
                    set({ ...kind, templates });
                  }}
                />
              </Field>
            ))}
          </Section>
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "recentEvents":
      return (
        <>
          <div className="grid grid-cols-2 gap-2">
            <Num label="Items" min={1} max={25} value={kind.maxItems} onChange={(maxItems) => set({ ...kind, maxItems })} />
            <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
          </div>
          <Kinds value={kind.kinds} onChange={(kinds) => set({ ...kind, kinds })} />
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "goal":
      return (
        <>
          <Field label="Title" htmlFor="ov-goal-title">
            <TextInput id="ov-goal-title" value={kind.title} maxLength={200} onChange={(e) => set({ ...kind, title: e.target.value })} />
          </Field>
          <div className="grid grid-cols-2 gap-2">
            <Num label="Progress" min={0} value={kind.current} onChange={(current) => set({ ...kind, current: Math.max(0, current) })} />
            <Num label="Target" min={1} value={kind.target} onChange={(target) => set({ ...kind, target })} />
          </div>
          <div className="flex flex-wrap gap-1">
            {[1, 5, 10].map((n) => (
              <Button key={n} size="sm" variant="secondary" onClick={() => set({ ...kind, current: kind.current + n })}>
                +{n}
              </Button>
            ))}
            <Button size="sm" variant="ghost" onClick={() => set({ ...kind, current: Math.max(0, kind.current - 1) })}>
              −1
            </Button>
            <Button size="sm" variant="ghost" onClick={() => set({ ...kind, current: 0 })}>
              Reset
            </Button>
          </div>
          <div className="grid grid-cols-2 gap-2">
            <ColorField label="Bar" value={kind.barColor} onChange={(barColor) => set({ ...kind, barColor })} />
            <ColorField label="Track" value={kind.trackColor} onChange={(trackColor) => set({ ...kind, trackColor })} />
          </div>
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "countdown":
      return (
        <>
          <Field label="Counts down to" htmlFor="ov-cd-time">
            <TextInput id="ov-cd-time" type="datetime-local" value={localDateTime(kind.targetMs)} onChange={(e) => e.target.value && set({ ...kind, targetMs: new Date(e.target.value).getTime() })} />
          </Field>
          <div className="flex flex-wrap gap-1">
            {[1, 5, 10, 15, 30].map((m) => (
              <Button key={m} size="sm" variant="secondary" onClick={() => set({ ...kind, targetMs: Date.now() + m * 60_000 })}>
                {m} min from now
              </Button>
            ))}
          </div>
          <Field label="Label" htmlFor="ov-cd-label">
            <TextInput id="ov-cd-label" value={kind.label} maxLength={200} placeholder="e.g. Starting in" onChange={(e) => set({ ...kind, label: e.target.value })} />
          </Field>
          <Field label="When it reaches zero" htmlFor="ov-cd-done">
            <TextInput id="ov-cd-done" value={kind.doneText} maxLength={200} onChange={(e) => set({ ...kind, doneText: e.target.value })} />
          </Field>
          <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "leaderboard":
      return (
        <>
          <Field label="Title" htmlFor="ov-lb-title">
            <TextInput id="ov-lb-title" value={kind.title} maxLength={200} onChange={(e) => set({ ...kind, title: e.target.value })} />
          </Field>
          <div className="grid grid-cols-2 gap-2">
            <Num label="Viewers shown" min={1} max={25} value={kind.count} onChange={(count) => set({ ...kind, count })} />
            <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
          </div>
          <p className="text-[11px] text-muted">From loyalty points (Bot & Commands › Loyalty). Empty until someone has points.</p>
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "nowPlaying":
      return (
        <>
          <FilePicker
            label="Song file"
            kind="text"
            value={kind.filePath}
            onChange={(filePath) => set({ ...kind, filePath })}
            hint="A text file your music app or a tool like Tuna or Snip keeps up to date. The first line is shown; nothing shows while it's empty."
          />
          <div className="grid grid-cols-2 gap-2">
            <Field label="Prefix" htmlFor="ov-np-prefix">
              <TextInput id="ov-np-prefix" value={kind.prefix} maxLength={200} onChange={(e) => set({ ...kind, prefix: e.target.value })} />
            </Field>
            <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
          </div>
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "viewerCount":
      return (
        <>
          <div className="grid grid-cols-2 gap-2">
            <Field label="Label" htmlFor="ov-vc-label">
              <TextInput id="ov-vc-label" value={kind.label} maxLength={200} onChange={(e) => set({ ...kind, label: e.target.value })} />
            </Field>
            <Field label="Platform" htmlFor="ov-vc-platform">
              <Select
                id="ov-vc-platform"
                value={kind.platform}
                onChange={(e) => set({ ...kind, platform: e.target.value })}
                options={[{ value: "", label: "All, added up" }, { value: "twitch", label: "Twitch" }, { value: "youtube", label: "YouTube" }, { value: "kick", label: "Kick" }, { value: "facebook", label: "Facebook" }]}
              />
            </Field>
          </div>
          <p className="text-[11px] text-muted">The numbers each platform reports for your stream, checked every minute while the bot is connected (Kick: when signed in). Nothing shows until a platform reports one.</p>
          <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "heartRate":
      return (
        <>
          <Field label="Label (optional)" htmlFor="ov-hr-label">
            <TextInput id="ov-hr-label" value={kind.label} maxLength={200} onChange={(e) => set({ ...kind, label: e.target.value })} />
          </Field>
          <Toggle label="Beating heart" checked={kind.beat} onChange={(beat) => set({ ...kind, beat })} />
          <Toggle label='Show "bpm"' checked={kind.showUnit} onChange={(showUnit) => set({ ...kind, showUnit })} />
          <div className="grid grid-cols-2 gap-2">
            <ColorField label="Heart" value={kind.heartColor} onChange={(heartColor) => set({ ...kind, heartColor })} />
            <ColorField label="Background" value={kind.background} onChange={(background) => set({ ...kind, background })} />
            <Num label="High from (0 = off)" min={0} max={300} value={kind.highBpm} onChange={(highBpm) => set({ ...kind, highBpm })} />
            <ColorField label="Colour when high" value={kind.highColor} onChange={(highColor) => set({ ...kind, highColor })} />
          </div>
          <p className="text-[11px] text-muted">Connect Pulsoid or HypeRate under Integrations. Nothing shows without a reading.</p>
          <StyleFields value={kind.style} fonts={fonts} onChange={(style) => set({ ...kind, style })} />
        </>
      );
    case "custom":
      return (
        <>
          <p className="text-[11px] text-muted">
            Runs in browser sources and in this preview, in a sandbox with no network access. Rogue Studio's own scenes can't run web code, so this widget doesn't appear there. Use <code>Rogue.on("chat" | "activity" | "viewers" | "chatDeleted", fn)</code> to react to events.
          </p>
          <Field label="HTML" htmlFor="ov-html">
            <TextArea id="ov-html" rows={4} className="font-mono text-xs" value={kind.html} onChange={(e) => set({ ...kind, html: e.target.value })} />
          </Field>
          <Field label="CSS" htmlFor="ov-css">
            <TextArea id="ov-css" rows={4} className="font-mono text-xs" value={kind.css} onChange={(e) => set({ ...kind, css: e.target.value })} />
          </Field>
          <Field label="JavaScript" htmlFor="ov-js">
            <TextArea id="ov-js" rows={6} className="font-mono text-xs" value={kind.js} onChange={(e) => set({ ...kind, js: e.target.value })} />
          </Field>
        </>
      );
  }
}

export function WidgetProperties({ widget, onChange, fonts }: { widget: Widget; onChange: (p: Patch) => void; fonts: string[] }) {
  const set = (p: Partial<Widget>) => onChange((w) => ({ ...w, ...p }));
  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between">
        <h2 className="text-sm font-semibold">{typeLabel(widget.kind.type)}</h2>
      </div>
      <Field label="Name" htmlFor="ov-wname">
        <TextInput id="ov-wname" value={widget.name} maxLength={80} onChange={(e) => set({ name: e.target.value })} />
      </Field>
      <div className="grid grid-cols-4 gap-2">
        <Num label="X" value={widget.x} onChange={(x) => set({ x })} />
        <Num label="Y" value={widget.y} onChange={(y) => set({ y })} />
        <Num label="Width" min={1} value={widget.width} onChange={(width) => set({ width: Math.max(1, width) })} />
        <Num label="Height" min={1} value={widget.height} onChange={(height) => set({ height: Math.max(1, height) })} />
      </div>
      <Num label="Opacity" suffix="%" min={0} max={100} value={Math.round(widget.opacity * 100)} onChange={(o) => set({ opacity: Math.min(1, Math.max(0, o / 100)) })} />
      <KindFields kind={widget.kind} fonts={fonts} set={(kind) => onChange((w) => ({ ...w, kind }))} />
    </div>
  );
}
