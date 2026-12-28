import { useReadyApp } from "../../app/AppContext";
import { sectionById, type SectionId } from "../../app/sections";
import { Badge, Card, PageHeader } from "../../components/ui";

// What each section will contain, straight from the product specification.
// Shown so users know what is coming; nothing here is interactive, because
// nothing here works yet.
const PLANS: Partial<Record<SectionId, { needs: string; items: string[] }>> = {
  destinations: {
    needs: "Requires the media engine's RTMP output (Milestone 2) and platform OAuth integrations.",
    items: [
      "Twitch, YouTube Live, Kick, Facebook Live, TikTok Live (where officially supported), custom RTMP and RTMPS",
      "Stream keys kept in the OS keychain, never in plain text or logs",
      "Independent output settings per destination, with encoder reuse when settings match",
      "Automatic reconnection with backoff; live bitrate, dropped frames and connection errors",
    ],
  },
  bot: {
    needs: "Requires platform chat APIs and sign-in (Twitch, YouTube, Kick where authorised).",
    items: [
      "Custom commands with aliases, permissions, cooldowns, variables and conditional or random responses",
      "No-code command builder: triggers, conditions, actions, delays",
      "Timers, moderation filters, loyalty points, leaderboards and giveaways",
      "Reactions to follows, subs, cheers, raids, donations and channel-point redemptions where each platform supports them",
    ],
  },
  audio: {
    needs: "Requires the media engine's audio pipeline (Milestone 2).",
    items: [
      "Mixer with per-channel volume, mute, solo, monitoring and meters",
      "Microphone, desktop and per-application capture where the OS supports it",
      "Noise suppression, gate, compressor, EQ and limiter; VST support subject to licensing",
    ],
  },
  recordings: {
    needs: "Requires the media engine's recording output (Milestone 3). Recording preferences can already be set in Settings.",
    items: [
      "Local recording while streaming, with separate audio tracks",
      "Replay buffer with a save-replay shortcut",
      "Recording history, file metadata and low-disk warnings",
    ],
  },
  analytics: {
    needs: "Requires running outputs (Milestone 4). System CPU and memory are already on the Overview.",
    items: [
      "Bitrate, FPS, dropped frames, encoder load, CPU, GPU and memory",
      "Destination health and chat activity",
      "Local measurements and platform-reported statistics labelled separately; nothing estimated",
    ],
  },
};

export function PlannedPage({ id }: { id: SectionId }) {
  const section = sectionById(id);
  const plan = PLANS[id];
  const { isPro } = useReadyApp();
  return (
    <div>
      <PageHeader title={section.label} description={section.summary} />
      <Card
        title={
          <span className="flex items-center gap-2">
            Not available yet <Badge tone="accent">Milestone {section.milestone}</Badge>
          </span>
        }
        description={plan?.needs}
      >
        <p className="mb-3 text-sm text-muted">
          {isPro ? "Planned scope:" : "When this part of Rogue Studio is ready, you will be able to use:"}
        </p>
        <ul className="list-disc space-y-1.5 pl-5 text-sm text-fg">
          {plan?.items.map((i) => <li key={i}>{i}</li>)}
        </ul>
      </Card>
    </div>
  );
}
