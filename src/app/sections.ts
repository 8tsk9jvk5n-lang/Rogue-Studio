import {
  Activity,
  AudioLines,
  Bot,
  Clapperboard,
  Disc3,
  Layers,
  LayoutDashboard,
  Plug,
  Puzzle,
  RadioTower,
  Settings,
  Workflow,
  type LucideIcon,
} from "lucide-react";

export type SectionId =
  | "overview"
  | "studio"
  | "destinations"
  | "bot"
  | "overlays"
  | "audio"
  | "recordings"
  | "automation"
  | "analytics"
  | "integrations"
  | "plugins"
  | "settings";

export interface Section {
  id: SectionId;
  label: string;
  icon: LucideIcon;
  group: string;
  summary: string;
}

// Order and ids must match `SECTIONS` in crates/rogue-studio-core/src/settings.rs.
export const SECTIONS: readonly Section[] = [
  { id: "overview", label: "Overview", icon: LayoutDashboard, group: "Your stream", summary: "What's ready, what's next, and how your computer is doing." },
  { id: "studio", label: "Studio", icon: Clapperboard, group: "Your stream", summary: "Build what viewers see: your screen, camera, images and text." },
  { id: "destinations", label: "Destinations", icon: RadioTower, group: "Your stream", summary: "Where your stream goes: Twitch, YouTube, Kick and others." },
  { id: "audio", label: "Audio", icon: AudioLines, group: "Your stream", summary: "How loud everything is." },
  { id: "recordings", label: "Recordings", icon: Disc3, group: "Your stream", summary: "Record to your computer, save replays, find old recordings." },
  { id: "analytics", label: "Analytics", icon: Activity, group: "Your stream", summary: "How well your past streams were sent." },
  { id: "bot", label: "Bot & Commands", icon: Bot, group: "Your community", summary: "A chatbot: commands, timers, moderation, points and giveaways." },
  { id: "overlays", label: "Overlays", icon: Layers, group: "Your community", summary: "Chat, alerts, goals and countdowns over your stream." },
  { id: "automation", label: "Automation", icon: Workflow, group: "More", summary: "When something happens, do something." },
  { id: "integrations", label: "Integrations", icon: Plug, group: "More", summary: "Stream Deck, heart rate, tips, charity, Crowd Control and other apps." },
  { id: "plugins", label: "Plugins", icon: Puzzle, group: "More", summary: "Extra features made by others." },
  { id: "settings", label: "Settings", icon: Settings, group: "More", summary: "Resolution, recording, sound, backups and updates." },
] as const;

export function isSectionId(v: string): v is SectionId {
  return SECTIONS.some((s) => s.id === v);
}

export function sectionById(id: SectionId): Section {
  return SECTIONS.find((s) => s.id === id)!;
}
