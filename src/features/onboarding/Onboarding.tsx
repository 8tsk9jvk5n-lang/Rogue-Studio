import { ArrowRight, CircleCheck, CircleDashed, ShieldCheck, TriangleAlert } from "lucide-react";
import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Field, TextInput, cx } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { ProfileTemplateId, TemplateInfo, UiMode } from "../../lib/types";
import { TEMPLATE_META, TEMPLATE_ORDER } from "../settings/templates";

const STEPS = ["Welcome", "Experience", "Profile", "Security", "Ready"] as const;

function Choice({ selected, onClick, title, body }: { selected: boolean; onClick: () => void; title: string; body: string }) {
  return (
    <button
      type="button"
      role="radio"
      aria-checked={selected}
      onClick={onClick}
      className={cx(
        "w-full rounded-md border px-4 py-3 text-left transition-colors",
        selected ? "border-accent bg-accent-soft" : "border-line-strong hover:border-faint",
      )}
    >
      <p className="text-sm font-medium">{title}</p>
      <p className="mt-0.5 text-xs text-muted">{body}</p>
    </button>
  );
}

/**
 * First-run guided setup. Every step writes real configuration:
 * interface mode, the active profile's name and video preset, and a real
 * keychain self-test. Skipping is always possible.
 */
export function Onboarding() {
  const app = useReadyApp();
  const profile = app.activeProfile;
  const [step, setStep] = useState(0);
  const [mode, setMode] = useState<UiMode>(app.settings.uiMode);
  const [name, setName] = useState(profile?.name === "Default" ? "" : (profile?.name ?? ""));
  const [template, setTemplate] = useState<ProfileTemplateId>("standard");
  const [templates, setTemplates] = useState<TemplateInfo[]>([]);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    app.backend.listProfileTemplates().then(setTemplates).catch(() => setTemplates([]));
  }, [app.backend]);

  async function guarded(fn: () => Promise<void>) {
    setBusy(true);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }

  const next = () => setStep((s) => Math.min(s + 1, STEPS.length - 1));

  const finish = () => guarded(async () => {
    await app.updateSettings({ onboardingCompleted: true });
  });

  const saveMode = () => guarded(async () => {
    await app.updateSettings({ uiMode: mode });
    next();
  });

  const saveProfile = () => guarded(async () => {
    if (!profile) throw new Error("No active profile.");
    const finalName = name.trim() || "My stream";
    if (finalName !== profile.name) await app.renameProfile(profile.id, finalName);
    const t = templates.find((x) => x.id === template);
    if (t) await app.saveProfileSettings(profile.id, { ...profile.settings, video: t.settings.video });
    next();
  });

  const report = app.selfTest;
  const runCheck = () => guarded(app.runSelfTest);

  return (
    <div className="flex h-full items-start justify-center overflow-y-auto bg-bg p-6 pt-[14vh]">
      <div className="w-full max-w-xl rounded-xl border border-line bg-panel shadow-2xl">
        <div className="flex items-center gap-3 border-b border-line px-6 py-4">
          <img src="/mark.png" alt="" className="size-8" />
          <div className="flex-1">
            <p className="text-sm font-semibold">Set up Rogue Studio</p>
            <p className="text-xs text-muted">Step {step + 1} of {STEPS.length}: {STEPS[step]}</p>
          </div>
          <Button variant="ghost" size="sm" onClick={finish}>Skip setup</Button>
        </div>
        <ol className="flex gap-1 px-6 pt-4" aria-hidden>
          {STEPS.map((s, i) => (
            <li key={s} className={cx("h-1 flex-1 rounded-full", i <= step ? "bg-accent" : "bg-panel-3")} />
          ))}
        </ol>

        <div className="space-y-4 px-6 py-5">
          {step === 0 && (
            <>
              <img src="/logo.png" alt="Rogue Studio" className="mx-auto h-40 w-auto" />
              <h2 className="text-center text-lg font-semibold">Your stream. Your studio. Your rules.</h2>
              <p className="text-sm text-muted">
                This takes about a minute. You'll choose how much detail you want to see, set up your first profile and check
                that your stream keys can be stored safely.
              </p>
              <p className="text-sm text-muted">
                This early version can already send a test stream of your screen. Scenes, recording and multistreaming arrive
                in the next milestones, and everything you set up now carries over.
              </p>
            </>
          )}

          {step === 1 && (
            <div role="radiogroup" aria-label="Experience" className="space-y-2">
              <h2 className="text-base font-semibold">Have you streamed before?</h2>
              <Choice selected={mode === "beginner"} onClick={() => setMode("beginner")} title="I'm new to streaming"
                body="Beginner Mode: recommended settings, plain explanations, fewer knobs." />
              <Choice selected={mode === "professional"} onClick={() => setMode("professional")} title="I've used OBS or similar tools"
                body="Professional Mode: every encoder, colour and routing option." />
            </div>
          )}

          {step === 2 && (
            <>
              <h2 className="text-base font-semibold">Your first profile</h2>
              <Field label="Profile name" htmlFor="ob-name" hint="For example your channel name, or what you stream.">
                <TextInput id="ob-name" value={name} maxLength={64} placeholder="My stream" onChange={(e) => setName(e.target.value)} />
              </Field>
              <div role="radiogroup" aria-label="Video preset" className="grid grid-cols-2 gap-2">
                {TEMPLATE_ORDER.map((id) => (
                  <Choice key={id} selected={template === id} onClick={() => setTemplate(id)} title={TEMPLATE_META[id].label} body={TEMPLATE_META[id].description} />
                ))}
              </div>
              <p className="text-xs text-muted">Not sure? Standard works for most people. You can change it any time in Settings.</p>
            </>
          )}

          {step === 3 && (
            <>
              <h2 className="text-base font-semibold">Keep your stream keys safe</h2>
              <p className="text-sm text-muted">
                A stream key lets anyone broadcast to your channel. Rogue Studio stores keys and sign-ins in your operating system's
                keychain, never in its own files or logs. Let's confirm the keychain is reachable.
              </p>
              <div className="flex items-center gap-3 rounded-md border border-line bg-bg px-3 py-3">
                {report ? (
                  report.ok ? <CircleCheck className="size-5 text-success" aria-hidden /> : <TriangleAlert className="size-5 text-danger" aria-hidden />
                ) : (
                  <CircleDashed className="size-5 text-muted" aria-hidden />
                )}
                <p className="flex-1 text-sm">
                  {report ? <><span className="font-medium">{report.backend}</span><span className="text-muted"> · {report.detail}</span></> : <span className="text-muted">Not checked yet.</span>}
                </p>
                <Button size="sm" icon={<ShieldCheck className="size-3.5" />} busy={busy} onClick={runCheck}>{report ? "Check again" : "Check"}</Button>
              </div>
              {report && !report.ok && (
                <p className="text-xs text-muted">You can continue. Rogue Studio will refuse to save stream keys until this works, rather than storing them unsafely.</p>
              )}
            </>
          )}

          {step === 4 && (
            <>
              <h2 className="text-base font-semibold">You're set up</h2>
              <ul className="space-y-1.5 text-sm">
                <li className="flex gap-2"><CircleCheck className="mt-0.5 size-4 text-success" aria-hidden />Interface mode and profile saved</li>
                <li className="flex gap-2"><CircleDashed className="mt-0.5 size-4 text-muted" aria-hidden /><span className="text-muted">Test stream: ready in Studio. Scenes and live preview: next</span></li>
                <li className="flex gap-2"><CircleDashed className="mt-0.5 size-4 text-muted" aria-hidden /><span className="text-muted">Recording and audio mixer: Milestone 3</span></li>
                <li className="flex gap-2"><CircleDashed className="mt-0.5 size-4 text-muted" aria-hidden /><span className="text-muted">Twitch, YouTube, Kick and multistreaming: Milestone 4</span></li>
              </ul>
            </>
          )}

          {error && <p role="alert" className="text-sm text-danger">{error}</p>}
        </div>

        <div className="flex justify-between border-t border-line px-6 py-4">
          <Button variant="ghost" disabled={step === 0 || busy} onClick={() => setStep((s) => s - 1)}>Back</Button>
          {step === 0 && <Button variant="primary" onClick={next} icon={<ArrowRight className="size-4" />}>Get started</Button>}
          {step === 1 && <Button variant="primary" busy={busy} onClick={saveMode}>Continue</Button>}
          {step === 2 && <Button variant="primary" busy={busy} onClick={saveProfile}>Continue</Button>}
          {step === 3 && <Button variant="primary" disabled={busy} onClick={next}>{report ? (report.ok ? "Continue" : "Continue anyway") : "Continue without checking"}</Button>}
          {step === 4 && <Button variant="primary" busy={busy} onClick={finish}>Open Rogue Studio</Button>}
        </div>
      </div>
    </div>
  );
}
