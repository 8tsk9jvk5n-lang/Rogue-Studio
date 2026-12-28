export function formatBytes(bytes: number | null | undefined): string {
  if (bytes == null || !Number.isFinite(bytes)) return "—";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let v = bytes;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v >= 100 || i === 0 ? v.toFixed(0) : v.toFixed(1)} ${units[i]}`;
}

export function formatPercent(v: number | null | undefined): string {
  if (v == null || !Number.isFinite(v)) return "—";
  return `${v.toFixed(v < 10 ? 1 : 0)}%`;
}

export function resolutionLabel(w: number, h: number): string {
  const named: Record<string, string> = {
    "1280x720": "720p",
    "1920x1080": "1080p",
    "2560x1440": "1440p",
    "3840x2160": "4K",
  };
  return named[`${w}x${h}`] ?? `${w}×${h}`;
}

export function osLabel(os: string): string {
  return ({ windows: "Windows", macos: "macOS", linux: "Linux" } as Record<string, string>)[os] ?? os;
}
