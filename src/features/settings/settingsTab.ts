/** Lets other screens open Settings on a given tab, also while it's open. */
let requested: string | null = null;
const listeners = new Set<(tab: string) => void>();

export function requestSettingsTab(tab: string) {
  if (listeners.size > 0) {
    for (const l of listeners) l(tab);
  } else {
    requested = tab;
  }
}

/** The tab asked for before Settings opened, once. */
export function takeSettingsTab(): string | null {
  const t = requested;
  requested = null;
  return t;
}

/** Called by an open Settings page; returns the unsubscribe function. */
export function onSettingsTabRequest(listener: (tab: string) => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}
