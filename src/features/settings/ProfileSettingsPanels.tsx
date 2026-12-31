import { FolderOpen, RotateCcw } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Card, Field, Notice, Select, TextInput, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Profile, ProfileSettings, ProfileTemplateId, TemplateInfo } from "../../lib/types";
import { MIN_SIDE, RESOLUTIONS, outputSizes, sameShape, sentWidth, sizeKey, sizeLabel, type Size } from "../../lib/resolutions";
import { PROFILE_WAITS } from "./profileWaits";
import { TEMPLATE_META, TEMPLATE_ORDER } from "./templates";

export type ProfileSection = "video" | "recording" | "audio";

function same(a: unknown, b: unknown) {
  return JSON.stringify(a) === JSON.stringify(b);
}

/** Draft editing for the active profile with explicit Save / Revert. */
function useDraft(profile: Profile) {
  const { backend, saveProfileSettings } = useReadyApp();
  const [draft, setDraft] = useState<ProfileSettings>(profile.settings);
  const [error, setError] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [saved, setSaved] = useState<{ waits: boolean } | null>(null);

  useEffect(() => {
    setDraft(profile.settings);
    setError(null);
  }, [profile.id, profile.settings]);

  return {
    draft,
    setDraft,
    dirty: !same(draft, profile.settings),
    error,
    saving,
    saved,
    revert: () => {
      setDraft(profile.settings);
      setError(null);
    },
    save: async () => {
      const v = draft.video;
      const dims = [v.baseWidth, v.baseHeight, v.outputWidth, v.outputHeight];
      if (dims.some((n) => !Number.isInteger(n))) {
        setError("Enter whole numbers for every resolution value.");
        return;
      }
      setSaving(true);
      setError(null);
      try {
        await saveProfileSettings(profile.id, draft);
        setSaved({ waits: await backend.profileWaits().catch(() => false) });
      } catch (e) {
        setError(toBackendError(e).message);
      } finally {
        setSaving(false);
      }
    },
  };
}

type Draft = ReturnType<typeof useDraft>;

function SaveBar({ d }: { d: Draft }) {
  return (
    <div className="mt-4 flex items-center justify-end gap-3 border-t border-line pt-4">
      {d.error && <p role="alert" className="mr-auto text-sm text-danger">{d.error}</p>}
      {!d.error && !d.dirty && d.saved && <p role="status" className={cx("mr-auto text-xs", d.saved.waits ? "text-warning" : "text-success")}>Saved. {d.saved.waits && PROFILE_WAITS}</p>}
      <Button variant="ghost" icon={<RotateCcw className="size-3.5" />} disabled={!d.dirty} onClick={d.revert}>Revert</Button>
      <Button variant="primary" disabled={!d.dirty} busy={d.saving} onClick={d.save}>Save changes</Button>
    </div>
  );
}

const FPS_OPTIONS = ["24", "25", "29.97", "30", "50", "59.94", "60"].map((v) => ({ value: v, label: `${v} fps` }));
function NumberInput({ id, value, onChange, label }: { id: string; value: number; onChange: (n: number) => void; label: string }) {
  return (
    <TextInput
      id={id}
      aria-label={label}
      type="number"
      inputMode="numeric"
      min={2}
      step={2}
      value={Number.isFinite(value) ? value : ""}
      onChange={(e) => onChange(e.target.value === "" ? NaN : Number(e.target.value))}
      className="w-28 font-mono"
    />
  );
}

function ResolutionField({ id, label, hint, w, h, groups, onChange }: {
  id: string;
  label: string;
  hint: string;
  w: number;
  h: number;
  groups: { group: string; sizes: Size[] }[];
  onChange: (w: number, h: number) => void;
}) {
  const listed = groups.some((g) => g.sizes.some((x) => x.w === w && x.h === h));
  return (
    <Field label={label} hint={hint} htmlFor={`${id}-preset`}>
      <div className="flex flex-wrap items-center gap-2">
        <Select
          id={`${id}-preset`}
          className="w-64"
          value={listed ? sizeKey(w, h) : "custom"}
          onChange={(e) => {
            if (e.target.value === "custom") return;
            const [nw, nh] = e.target.value.split("x").map(Number);
            onChange(nw, nh);
          }}
          options={[
            ...groups.flatMap((g) => g.sizes.map((x) => ({ value: sizeKey(x.w, x.h), label: sizeLabel(x), group: g.group }))),
            { value: "custom", label: "Custom: type it here →" },
          ]}
        />
        <NumberInput id={`${id}-w`} label={`${label} width`} value={w} onChange={(n) => onChange(n, h)} />
        <span className="text-muted">×</span>
        <NumberInput id={`${id}-h`} label={`${label} height`} value={h} onChange={(n) => onChange(w, n)} />
      </div>
    </Field>
  );
}

function VideoPanel({ d }: { d: Draft }) {
  const { backend, isPro } = useReadyApp();
  const [templates, setTemplates] = useState<TemplateInfo[]>([]);
  useEffect(() => {
    backend.listProfileTemplates().then(setTemplates).catch(() => setTemplates([]));
  }, [backend]);

  const [screens, setScreens] = useState<Size[]>([]);
  useEffect(() => {
    backend.listScreens().then(setScreens, () => setScreens([]));
  }, [backend]);

  const v = d.draft.video;
  const canvas = { w: v.baseWidth, h: v.baseHeight };
  const output = { w: v.outputWidth, h: v.outputHeight };
  const valid = canvas.w >= MIN_SIDE && canvas.h >= MIN_SIDE;
  const stretched = valid && !sameShape(output, canvas);

  /** The output goes along when it was the whole canvas, or doesn't suit the new one. */
  function setCanvas(w: number, h: number) {
    const whole = output.w === sentWidth(canvas.w) && output.h === canvas.h;
    const suits = output.w <= w && output.h <= h && sameShape(output, { w, h });
    setV({ baseWidth: w, baseHeight: h, ...(whole || !suits ? { outputWidth: sentWidth(w), outputHeight: h } : {}) });
  }
  const setV = (patch: Partial<typeof v>) => d.setDraft({ ...d.draft, video: { ...v, ...patch } });
  const matching = templates.find((t) => same(t.settings.video, v))?.id;

  function apply(id: ProfileTemplateId) {
    const t = templates.find((x) => x.id === id);
    if (t) d.setDraft({ ...d.draft, video: t.settings.video });
  }

  return (
    <Card title="Video" description="Canvas and output resolution, frame rate and colour.">
      <div className="mb-5">
        <p className="mb-2 text-xs font-medium">Quick presets</p>
        <div role="radiogroup" aria-label="Video preset" className="grid grid-cols-2 gap-2 xl:grid-cols-4">
          {TEMPLATE_ORDER.map((id) => (
            <button
              key={id}
              type="button"
              role="radio"
              aria-checked={matching === id}
              disabled={!templates.length}
              onClick={() => apply(id)}
              className={cx(
                "rounded-md border px-3 py-2.5 text-left transition-colors disabled:opacity-50",
                matching === id ? "border-accent bg-accent-soft" : "border-line-strong hover:border-faint",
              )}
            >
              <p className="text-sm font-medium">{TEMPLATE_META[id].label}</p>
              <p className="mt-0.5 text-xs text-muted">{TEMPLATE_META[id].description}</p>
            </button>
          ))}
        </div>
      </div>

      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        <ResolutionField
          id="canvas"
          label="Canvas (base) resolution"
          hint="The size you build your scenes at. Usually that of your screen; choose a vertical one for TikTok or Shorts."
          w={v.baseWidth}
          h={v.baseHeight}
          groups={[...(screens.length ? [{ group: "Your screens", sizes: screens }] : []), ...RESOLUTIONS]}
          onChange={setCanvas}
        />
        <ResolutionField
          id="output"
          label="Output (scaled) resolution"
          hint="What viewers get. A smaller one needs less upload speed and a lighter computer."
          w={v.outputWidth}
          h={v.outputHeight}
          groups={[{ group: "Same shape as your canvas", sizes: valid ? outputSizes(canvas) : [] }]}
          onChange={(outputWidth, outputHeight) => setV({ outputWidth, outputHeight })}
        />
        {stretched && (
          <Notice tone="warning" title="The output has another shape than the canvas" className="lg:col-span-2">
            The picture will look stretched. Choose an output from the list to keep it right.
          </Notice>
        )}
        {(v.outputWidth > 4096 || v.outputHeight > 4096) && (
          <Notice tone="info" title="This is very big for a stream" className="lg:col-span-2">
            Many graphics cards can't encode H.264 with a side longer than 4096. If going live or recording fails, choose a smaller output.
          </Notice>
        )}
        <Field label="Frame rate" htmlFor="fps" hint="60 fps looks smoother for games but needs roughly 1.5× the bitrate of 30 fps.">
          <Select id="fps" className="w-36" value={v.fps} onChange={(e) => setV({ fps: e.target.value as typeof v.fps })} options={FPS_OPTIONS} />
        </Field>

        {isPro && (
          <>
            <Field label="Downscale filter" htmlFor="scale">
              <Select
                id="scale"
                className="w-64"
                value={v.scaleFilter}
                onChange={(e) => setV({ scaleFilter: e.target.value as typeof v.scaleFilter })}
                options={[
                  { value: "bilinear", label: "Bilinear (fastest)" },
                  { value: "area", label: "Area" },
                  { value: "bicubic", label: "Bicubic" },
                  { value: "lanczos", label: "Lanczos (sharpest)" },
                ]}
              />
            </Field>
            <Field label="Colour format" htmlFor="cformat">
              <Select id="cformat" className="w-64" value={v.colorFormat} onChange={(e) => setV({ colorFormat: e.target.value as typeof v.colorFormat })}
                options={[
                  { value: "nv12", label: "NV12 (8-bit, recommended)" },
                  { value: "i420", label: "I420 (8-bit)" },
                  { value: "i444", label: "I444 (8-bit, full chroma)" },
                  { value: "p010", label: "P010 (10-bit, HDR)" },
                ]}
              />
            </Field>
            <Field label="Colour space" htmlFor="cspace">
              <Select id="cspace" className="w-64" value={v.colorSpace} onChange={(e) => setV({ colorSpace: e.target.value as typeof v.colorSpace })}
                options={[
                  { value: "rec709", label: "Rec. 709" },
                  { value: "srgb", label: "sRGB" },
                  { value: "rec2100Pq", label: "Rec. 2100 (PQ)" },
                  { value: "rec2100Hlg", label: "Rec. 2100 (HLG)" },
                ]}
              />
            </Field>
            <Field label="Colour range" htmlFor="crange" hint="Limited is correct for almost every streaming platform.">
              <Select id="crange" className="w-64" value={v.colorRange} onChange={(e) => setV({ colorRange: e.target.value as typeof v.colorRange })}
                options={[{ value: "limited", label: "Limited" }, { value: "full", label: "Full" }]}
              />
            </Field>
          </>
        )}
      </div>
      <SaveBar d={d} />
    </Card>
  );
}

function RecordingPanel({ d }: { d: Draft }) {
  const { backend, info, isPro } = useReadyApp();
  const r = d.draft.recording;
  const setR = (patch: Partial<typeof r>) => d.setDraft({ ...d.draft, recording: { ...r, ...patch } });
  return (
    <Card title="Recording" description="Used by Record, the replay buffer and the Recordings page.">
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        <Field label="Recording folder" htmlFor="rec-dir" hint={`Leave empty to use ${info.paths.defaultRecordingDir ?? "your Videos folder"}.`}>
          <div className="flex gap-2">
            <div className="min-w-0 flex-1">
              <TextInput
                id="rec-dir"
                placeholder={info.paths.defaultRecordingDir ?? ""}
                value={r.directory ?? ""}
                onChange={(e) => setR({ directory: e.target.value === "" ? null : e.target.value })}
              />
            </div>
            <Button icon={<FolderOpen className="size-3.5" />} aria-label="Choose recording folder" onClick={() => void backend.pickFolder().then((directory) => directory && setR({ directory }), () => {})}>
              Choose…
            </Button>
          </div>
        </Field>
        <Field
          label="File format"
          htmlFor="rec-format"
          hint={r.container === "mp4" || r.container === "mov" ? "A crash or power cut can make this file unreadable. Fragmented MP4 or MKV avoid that." : "Recoverable if Rogue Studio or your computer stops unexpectedly."}
        >
          <Select id="rec-format" className="w-56" value={r.container} onChange={(e) => setR({ container: e.target.value as typeof r.container })}
            options={[
              { value: "fragmentedMp4", label: "Fragmented MP4 (recommended)" },
              { value: "mkv", label: "MKV" },
              { value: "mp4", label: "MP4" },
              { value: "mov", label: "MOV" },
            ]}
          />
        </Field>
        <Field label="Recording quality (kbps)" htmlFor="rec-bitrate" hint="12,000 suits 1080p; higher keeps more detail for editing but makes bigger files.">
          <TextInput id="rec-bitrate" type="number" min={500} max={200000} step={500} className="w-32 font-mono" value={r.videoBitrateKbps}
            onChange={(e) => setR({ videoBitrateKbps: Math.round(Number(e.target.value) || 0) })} />
        </Field>
        <Field label="Replay buffer length (seconds)" htmlFor="rec-replay" hint="How far back Save replay reaches.">
          <TextInput id="rec-replay" type="number" min={5} max={600} className="w-28 font-mono" value={r.replaySeconds}
            onChange={(e) => setR({ replaySeconds: Math.round(Number(e.target.value) || 0) })} />
        </Field>
        {isPro && (
          <>
            <Field label="Audio tracks to record" htmlFor="rec-track-1" hint="Choose which sources play on each track in the Audio page. Track 1 is also the stream mix.">
              <div className="flex gap-3">
                {[0, 1, 2, 3, 4, 5].map((t) => (
                  <label key={t} className="flex items-center gap-1 text-sm">
                    <input id={`rec-track-${t + 1}`} type="checkbox" aria-label={`Record track ${t + 1}`} checked={(r.audioTracks & (1 << t)) !== 0}
                      onChange={(e) => setR({ audioTracks: e.target.checked ? r.audioTracks | (1 << t) : r.audioTracks & ~(1 << t) })} />
                    {t + 1}
                  </label>
                ))}
              </div>
            </Field>
            <Field label="Replay buffer memory limit (MB)" htmlFor="rec-replay-mb">
              <TextInput id="rec-replay-mb" type="number" min={64} max={8192} className="w-28 font-mono" value={r.replayMaxMb}
                onChange={(e) => setR({ replayMaxMb: Math.round(Number(e.target.value) || 0) })} />
            </Field>
            <Field label="File name pattern" htmlFor="rec-pattern" hint="%Y year, %m month, %d day, %H hour, %M minute, %S second.">
              <TextInput id="rec-pattern" className="font-mono" value={r.filenamePattern} onChange={(e) => setR({ filenamePattern: e.target.value })} />
            </Field>
            <Field label="Warn when free space drops below (GB)" htmlFor="rec-disk">
              <TextInput id="rec-disk" type="number" min={0} className="w-28 font-mono" value={r.lowDiskWarningGb}
                onChange={(e) => setR({ lowDiskWarningGb: Math.max(0, Math.floor(Number(e.target.value) || 0)) })} />
            </Field>
          </>
        )}
      </div>
      <SaveBar d={d} />
    </Card>
  );
}

function AudioPanel({ d }: { d: Draft }) {
  const a = d.draft.audio;
  const setA = (patch: Partial<typeof a>) => d.setDraft({ ...d.draft, audio: { ...a, ...patch } });
  return (
    <Card title="Audio" description="Sound quality for this profile. How loud everything is, you set in the mixer on the Audio page.">
      <div className="grid grid-cols-1 gap-5 lg:grid-cols-2">
        <Field label="Sample rate" htmlFor="sr" hint="48 kHz matches every major streaming platform.">
          <Select id="sr" className="w-40" value={a.sampleRate} onChange={(e) => setA({ sampleRate: e.target.value as typeof a.sampleRate })}
            options={[{ value: "48000", label: "48 kHz" }, { value: "44100", label: "44.1 kHz" }]} />
        </Field>
        <Field label="Channels" htmlFor="ch">
          <Select id="ch" className="w-40" value={a.channels} onChange={(e) => setA({ channels: e.target.value as typeof a.channels })}
            options={[{ value: "stereo", label: "Stereo" }, { value: "mono", label: "Mono" }]} />
        </Field>
      </div>
      <SaveBar d={d} />
    </Card>
  );
}

export function ProfileSettingsPanel({ section }: { section: ProfileSection }) {
  const { activeProfile } = useReadyApp();
  if (!activeProfile) return <Notice tone="danger" title="No active profile" />;
  return <Inner key={activeProfile.id} profile={activeProfile} section={section} />;
}

function Inner({ profile, section }: { profile: Profile; section: ProfileSection }) {
  const d = useDraft(profile);
  return (
    <div className="space-y-3">
      <p className="text-xs text-muted">
        Editing profile <span className="font-medium text-fg">{profile.name}</span>
      </p>
      {section === "video" && <VideoPanel d={d} />}
      {section === "recording" && <RecordingPanel d={d} />}
      {section === "audio" && <AudioPanel d={d} />}
    </div>
  );
}
