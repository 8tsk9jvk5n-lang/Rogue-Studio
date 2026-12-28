import { ExternalLink } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Card } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { ComingUpItem } from "../../lib/types";
import { whileVisible } from "../../lib/visible";
import { requestSettingsTab } from "../settings/settingsTab";

const EVERY = 5 * 60_000;

/** A day without a time is the same day everywhere, so it's read as it's written. */
export function whenOf(i: Pick<ComingUpItem, "at" | "day">, now = Date.now()) {
  const d = new Date(i.at);
  const n = new Date(now);
  const day = i.day ? Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), d.getUTCDate()) : Date.UTC(d.getFullYear(), d.getMonth(), d.getDate());
  const away = Math.round((day - Date.UTC(n.getFullYear(), n.getMonth(), n.getDate())) / 86_400_000);
  if (i.day && away < 0) return "Late";
  if (!i.day && i.at <= now) return "Now";
  const name =
    away === 0 ? "Today"
    : away === 1 ? "Tomorrow"
    : new Date(day).toLocaleDateString([], { weekday: "short", day: "numeric", month: "short", timeZone: "UTC" });
  return i.day ? name : `${name}, ${d.toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}`;
}

/**
 * Somebody's own next events and work in the other Rogue products. Only there when they signed in with
 * a Rogue ID and switched it on: without that this asks nothing and shows nothing.
 */
export function ComingUp() {
  const { backend, navigate } = useReadyApp();
  const [items, setItems] = useState<ComingUpItem[] | null>(null);
  const [old, setOld] = useState(false);
  const [ended, setEnded] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const load = useCallback(async () => {
    const before = await backend.backupOverview().catch(() => null);
    if (!before) return;
    if (!before.online || !before.person) return setItems(null);
    setEnded(false);
    try {
      const c = await backend.comingUp();
      setItems(c.on ? c.items : null);
      setOld(false);
    } catch {
      // The sign-in ended somewhere else: say so. Can't be reached: what was there stays.
      const now = await backend.backupOverview().catch(() => before);
      if (!now.person) {
        setItems(null);
        setEnded(true);
      } else setOld(true);
    }
  }, [backend]);

  useEffect(() => {
    void load();
    return whileVisible(() => void load(), EVERY);
  }, [load]);

  if (ended)
    return (
      <Card title="Coming up" className="xl:col-span-3">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-sm text-muted">You're signed out of Rogue ID, so your next events aren't here.</p>
          <Button
            size="sm"
            onClick={() => {
              requestSettingsTab("backup");
              navigate("settings");
            }}
          >
            Sign in again
          </Button>
        </div>
      </Card>
    );
  if (!items) return null;
  const open = (id: string) => {
    setError(null);
    backend.openComingUp(id).catch((e) => setError(toBackendError(e).message));
  };
  return (
    <Card title="Coming up" description="Your next events and work in Rogue products. Opens in your browser." className="xl:col-span-3">
      {items.length === 0 ? (
        <p className="text-sm text-muted">Nothing planned in the next 30 days.</p>
      ) : (
        <ul aria-label="Coming up" className="divide-y divide-line">
          {items.map((i) => (
            <li key={i.id} className="flex flex-wrap items-center gap-x-4 gap-y-1 py-2.5 first:pt-0 last:pb-0">
              <span className="w-36 shrink-0 text-xs text-muted">{whenOf(i)}</span>
              <span className="min-w-0 flex-1">
                <span className="block truncate text-sm font-medium" title={i.title}>
                  {i.title}
                </span>
                <span className="block text-xs text-muted">
                  {i.why ? `${i.why}, ` : ""}
                  {i.name}
                </span>
              </span>
              <Button size="sm" variant="ghost" icon={<ExternalLink size={14} />} aria-label={`Open ${i.title}`} onClick={() => open(i.id)}>
                Open
              </Button>
            </li>
          ))}
        </ul>
      )}
      {old && <p className="mt-3 text-xs text-muted">Can't be reached right now, so this may have changed.</p>}
      {error && (
        <p role="alert" className="mt-3 text-sm text-danger">
          {error}
        </p>
      )}
    </Card>
  );
}
