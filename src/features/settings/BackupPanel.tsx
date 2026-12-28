import { Cloud, Download, FolderOpen, LogIn, LogOut, RotateCcw, Trash2 } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Card, Dialog, KeyValue, Notice, Spinner, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { BackupOverview, BackupSummary, OnlineBackup } from "../../lib/types";

const when = (ms: number) => new Date(ms).toLocaleString([], { dateStyle: "medium", timeStyle: "short" });
const size = (bytes: number) => (bytes < 1024 * 1024 ? `${Math.max(1, Math.round(bytes / 1024))} KB` : `${(bytes / 1024 / 1024).toFixed(1)} MB`);

/** One that was read and can be put back. */
interface Ready {
  summary: BackupSummary;
  restore: () => Promise<void>;
}

function RestoreDialog({ ready, onClose }: { ready: Ready; onClose: () => void }) {
  const { summary: s } = ready;
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const restore = () => {
    setBusy(true);
    setError(null);
    ready.restore().catch((e) => {
      setError(toBackendError(e).message);
      setBusy(false);
    });
  };
  return (
    <Dialog
      open
      title="Put this backup back?"
      onClose={busy ? () => {} : onClose}
      footer={
        <>
          <Button disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" icon={<RotateCcw size={14} />} busy={busy} onClick={restore}>
            Put back and restart
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <KeyValue
          rows={[
            ["Made", `${when(s.createdAt)}, with version ${s.app}`],
            ["Scenes", `${s.scenes} in ${s.collections} ${s.collections === 1 ? "collection" : "collections"}`],
            ["Profiles", s.profiles],
            ["Destinations", s.destinations],
            ["Overlays", s.overlays],
            ["Automations", s.workflows],
            ["Chat commands", s.commands],
          ]}
        />
        <p className="text-sm">
          These take the place of what you have now{s.viewers ? ", loyalty points and automation variables too" : ""}. A copy of how it is now is
          saved first, in the folder “backups” of Rogue Studio's data folder.
        </p>
        <p className="text-sm text-muted">
          Stream keys and sign-ins are never in a backup. On another computer you fill them in again. Only put back a backup you made yourself.
        </p>
        {s.missingPlugins.length > 0 && (
          <Notice tone="info" title="Install these plugins first to keep their settings">
            {s.missingPlugins.join(", ")}
          </Notice>
        )}
        {error && (
          <p role="alert" className="text-sm text-danger">
            {error}
          </p>
        )}
      </div>
    </Dialog>
  );
}

function OnlinePart({ overview, setOverview, setReady }: { overview: BackupOverview; setOverview: (o: BackupOverview) => void; setReady: (r: Ready) => void }) {
  const { backend } = useReadyApp();
  const [list, setList] = useState<OnlineBackup[] | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [saved, setSaved] = useState(false);
  const [asking, setAsking] = useState<OnlineBackup | "all" | null>(null);
  const who = overview.person;

  /** Does it, and shows what went wrong. When the sign-in turned out to be over, the page says so too. */
  const run = useCallback(
    async (name: string, work: () => Promise<void>) => {
      setBusy(name);
      setError(null);
      try {
        await work();
      } catch (e) {
        setError(toBackendError(e).message);
        setOverview(await backend.backupOverview());
      } finally {
        setBusy(null);
      }
    },
    [backend, setOverview],
  );

  const sub = who?.sub;
  useEffect(() => {
    setList(null);
    if (sub) void run("list", async () => setList(await backend.onlineBackups()));
  }, [backend, run, sub]);

  const signIn = () => run("sign-in", async () => setOverview(await backend.onlineSignIn()));
  const alert = error && (
    <p role="alert" className="text-sm text-danger">
      {error}
    </p>
  );

  if (!who)
    return (
      <Card title="Online backup" description="Keep your last five backups online, and get them back on any computer.">
        <div className="space-y-4">
          <p className="max-w-2xl text-sm text-muted">
            You sign in with a Rogue ID, in your browser. Rogue Studio then sees your name. It sends no settings until you press “Back up now”, and works
            the same without signing in. You choose there whether Overview may also show your next events and work in Rogue products.
          </p>
          {busy === "sign-in" ? (
            <div className="flex items-center gap-3">
              <Spinner label="Waiting for your browser" />
              <Button size="sm" onClick={() => void backend.onlineCancelSignIn()}>
                Cancel
              </Button>
            </div>
          ) : (
            <Button icon={<LogIn size={14} />} onClick={signIn}>
              Sign in with Rogue ID
            </Button>
          )}
          {alert}
        </div>
      </Card>
    );

  return (
    <Card
      title="Online backup"
      description={`Signed in as ${who.name}`}
      actions={
        <Button size="sm" icon={<LogOut size={14} />} busy={busy === "sign-out"} disabled={!!busy} onClick={() => run("sign-out", async () => setOverview(await backend.onlineSignOut()))}>
          Sign out
        </Button>
      }
    >
      <div className="space-y-4">
        <div className="flex flex-wrap items-center gap-3">
          <Button
            variant="primary"
            icon={<Cloud size={14} />}
            busy={busy === "save"}
            disabled={!!busy}
            onClick={() =>
              run("save", async () => {
                setSaved(false);
                setList(await backend.saveBackupOnline());
                setSaved(true);
              })
            }
          >
            Back up now
          </Button>
          {saved && !error && <p className="text-sm text-success">Saved online.</p>}
        </div>
        {list === null ? (
          busy === "list" && <Spinner label="Looking for your backups" />
        ) : list.length === 0 ? (
          <p className="text-sm text-muted">No online backups yet.</p>
        ) : (
          <ul aria-label="Online backups" className="divide-y divide-line border-y border-line">
            {list.map((b) => (
              <li key={b.id} className="flex flex-wrap items-center justify-between gap-3 py-2">
                <div>
                  <p className="text-sm">{when(b.createdAt)}</p>
                  <p className="text-xs text-muted">
                    {size(b.bytes)}, made with version {b.app}
                  </p>
                </div>
                <div className="flex gap-2">
                  <Button
                    size="sm"
                    aria-label={`Put back the backup of ${when(b.createdAt)}`}
                    busy={busy === b.id}
                    disabled={!!busy}
                    onClick={() => run(b.id, async () => setReady({ summary: await backend.lookAtOnlineBackup(b.id), restore: () => backend.restoreOnlineBackup(b.id) }))}
                  >
                    Put back
                  </Button>
                  <Button size="sm" variant="ghost" aria-label={`Delete the backup of ${when(b.createdAt)}`} disabled={!!busy} icon={<Trash2 size={14} />} onClick={() => setAsking(b)} />
                </div>
              </li>
            ))}
          </ul>
        )}
        {list && list.length > 1 && (
          <Button size="sm" variant="ghost" disabled={!!busy} onClick={() => setAsking("all")}>
            Delete all online backups
          </Button>
        )}
        <p className="text-xs text-muted">The oldest one makes room when there are more than five. Viewers' names never go online: loyalty points and automation variables only fit in a file.</p>
        <p className="text-xs text-muted">Your next events and work on Overview: switch that on or off in your Rogue ID, under Connected products. Then sign in here again.</p>
        {alert}
      </div>
      {asking && (
        <Dialog
          open
          title={asking === "all" ? "Delete all online backups?" : `Delete the backup of ${when(asking.createdAt)}?`}
          onClose={() => setAsking(null)}
          footer={
            <>
              <Button onClick={() => setAsking(null)}>Cancel</Button>
              <Button
                variant="danger"
                onClick={() => {
                  const id = asking === "all" ? null : asking.id;
                  setAsking(null);
                  void run("delete", async () => setList(await backend.deleteOnlineBackup(id)));
                }}
              >
                Delete
              </Button>
            </>
          }
        >
          <p className="text-sm">This can't be undone. What's on this computer stays.</p>
        </Dialog>
      )}
    </Card>
  );
}

export function BackupPanel() {
  const { backend } = useReadyApp();
  const [overview, setOverview] = useState<BackupOverview | null>(null);
  const [viewers, setViewers] = useState(false);
  const [busy, setBusy] = useState<"save" | "open" | null>(null);
  const [saved, setSaved] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [ready, setReady] = useState<Ready | null>(null);

  useEffect(() => {
    backend.backupOverview().then(setOverview, (e) => setError(toBackendError(e).message));
  }, [backend]);

  async function run(name: "save" | "open", work: () => Promise<void>) {
    setBusy(name);
    setError(null);
    setSaved(false);
    try {
      await work();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(null);
    }
  }

  return (
    <div className="space-y-4">
      <Card title="Backup in a file" description="Your scenes, overlays, profiles, chat commands, automations and settings, in one file.">
        <div className="space-y-4">
          <Toggle
            label="Loyalty points and automation variables too"
            description="These can hold the names of your viewers, so they're left out unless you want them. Keep that file to yourself."
            checked={viewers}
            onChange={setViewers}
          />
          <div className="flex flex-wrap items-center gap-3">
            <Button icon={<Download size={14} />} busy={busy === "save"} disabled={!!busy} onClick={() => run("save", async () => setSaved(await backend.saveBackupFile(viewers)))}>
              Save a backup
            </Button>
            <Button
              icon={<FolderOpen size={14} />}
              busy={busy === "open"}
              disabled={!!busy}
              onClick={() =>
                run("open", async () => {
                  const f = await backend.lookAtBackupFile();
                  if (f) setReady({ summary: f.summary, restore: () => backend.restoreBackupFile(f.path) });
                })
              }
            >
              Put a backup back
            </Button>
            {saved && <p className="text-sm text-success">Saved.</p>}
          </div>
          <p className="text-xs text-muted">Never in it: stream keys, sign-ins, recordings, giveaways, stream history, and the pictures and sounds themselves. Those stay on this computer.</p>
          {error && (
            <p role="alert" className="text-sm text-danger">
              {error}
            </p>
          )}
        </div>
      </Card>
      {overview?.online && <OnlinePart overview={overview} setOverview={setOverview} setReady={setReady} />}
      {ready && <RestoreDialog ready={ready} onClose={() => setReady(null)} />}
    </div>
  );
}
