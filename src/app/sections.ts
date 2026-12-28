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

/** Sections with working functionality; the rest show their planned scope. */
export const AVAILABLE_SECTIONS: readonly SectionId[] = ["overview", "studio", "destinations", "bot", "overlays", "audio", "recordings", "automation", "analytics", "integrations", "plugins", "settings"];

export interface Section {
  id: SectionId;
  label: string;
  icon: LucideIcon;
  /** Milestone that delivers the section's core functionality. */
  milestone: number;
  summary: string;
}

// Order and ids must match `SECTIONS` in crates/rogue-studio-core/src/settings.rs.
export const SECTIONS: readonly Section[] = [
  { id: "overview", label: "Overview", icon: LayoutDashboard, milestone: 1, summary: "Setup status and live system resources." },
  { id: "studio", label: "Studio", icon: Clapperboard, milestone: 2, summary: "Scenes, sources, preview and program." },
  { id: "destinations", label: "Destinations", icon: RadioTower, milestone: 4, summary: "Where your stream goes, and how healthy each connection is." },
  { id: "bot", label: "Bot & Commands", icon: Bot, milestone: 5, summary: "The built-in chatbot: commands, timers, moderation, loyalty, giveaways." },
  { id: "overlays", label: "Overlays", icon: Layers, milestone: 6, summary: "Visual overlay and widget editor with browser-source output." },
  { id: "audio", label: "Audio", icon: AudioLines, milestone: 3, summary: "Mixer, meters, routing, monitoring and filters." },
  { id: "recordings", label: "Recordings", icon: Disc3, milestone: 3, summary: "Local recording, replay buffer and recording history." },
  { id: "automation", label: "Automation", icon: Workflow, milestone: 7, summary: "Visual workflows: when something happens, do something." },
  { id: "analytics", label: "Analytics", icon: Activity, milestone: 4, summary: "Stream health from real measurements and platform statistics." },
  { id: "integrations", label: "Integrations", icon: Plug, milestone: 10, summary: "Stream Deck, heart rate, tips, charity, Crowd Control and other apps." },
  { id: "plugins", label: "Plugins", icon: Puzzle, milestone: 7, summary: "Extensions running inside permission boundaries." },
  { id: "settings", label: "Settings", icon: Settings, milestone: 1, summary: "Profiles, video, recording, audio and diagnostics." },
] as const;

export function isSectionId(v: string): v is SectionId {
  return SECTIONS.some((s) => s.id === v);
}

export function sectionById(id: SectionId): Section {
  return SECTIONS.find((s) => s.id === id)!;
}
