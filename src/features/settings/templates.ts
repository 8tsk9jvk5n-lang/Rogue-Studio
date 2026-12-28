import type { ProfileTemplateId } from "../../lib/types";

// Labels only. The actual numbers come from the backend
// (`list_profile_templates`) so there is one source of truth.
export const TEMPLATE_META: Record<ProfileTemplateId, { label: string; description: string }> = {
  light: { label: "Light", description: "720p at 30 fps. Older computers or slower internet uploads." },
  standard: { label: "Standard", description: "1080p at 30 fps. Talk shows, art, music and most desktops." },
  gaming: { label: "Gaming", description: "720p at 60 fps. Smooth motion for fast games on typical uploads." },
  highQuality: { label: "High quality", description: "1080p at 60 fps. Strong computers with fast, stable uploads." },
};

export const TEMPLATE_ORDER: ProfileTemplateId[] = ["light", "standard", "gaming", "highQuality"];
