// Files dropped on the window: what kind of source each one becomes.
import { IMAGE_FILES, SOUND_FILES, VIDEO_FILES } from "../../lib/backend";
import type { SourceSpec } from "../../lib/types";

/** null: Rogue Studio can't show or play it. */
export function sourceForFile(path: string): SourceSpec | null {
  const type = path.split(".").pop()?.toLowerCase() ?? "";
  if (IMAGE_FILES.includes(type)) return { kind: "image", path };
  if (VIDEO_FILES.includes(type) || SOUND_FILES.includes(type)) return { kind: "mediaFile", path, looping: true };
  return null;
}
