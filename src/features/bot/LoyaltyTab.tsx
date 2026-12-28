import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Card, Dialog, Field, Notice, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { LoyaltyConfig, PointsBalance } from "../../lib/types";
import type { TabProps } from "./shared";

export function LoyaltyTab({ data, setData }: TabProps) {
  const { backend } = useReadyApp();
  const [l, setL] = useState<LoyaltyConfig>(data.loyalty);
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);
  const [search, setSearch] = useState("");
  const [rows, setRows] = useState<PointsBalance[] | null>(null);
  const [edit, setEdit] = useState<{ row: PointsBalance; value: string } | null>(null);
  const [confirmReset, setConfirmReset] = useState(false);

  useEffect(() => {
    const t = setTimeout(() => backend.listBotPoints(search || null).then(setRows).catch(() => setRows([])), 200);
    return () => clearTimeout(t);
  }, [backend, search]);

  async function save() {
    try {
      setData(await backend.setBotLoyalty(l));
      setMsg({ ok: true, text: "Loyalty saved." });
    } catch (e) {
      setMsg({ ok: false, text: toBackendError(e).message });
    }
  }

  return (
    <div className="grid gap-4 xl:grid-cols-[24rem_1fr]">
      <Card title="Loyalty points" description="Viewers earn points for chatting while you're live." actions={<Button size="sm" variant="primary" onClick={() => void save()}>Save</Button>}>
        <div className="space-y-3">
          <Toggle checked={l.enabled} label="Award points" onChange={(v) => setL({ ...l, enabled: v })} />
          <div className="grid grid-cols-2 gap-3">
            <Field label="Name" htmlFor="loy-name">
              <TextInput id="loy-name" value={l.pointsName} maxLength={30} onChange={(e) => setL({ ...l, pointsName: e.target.value })} />
            </Field>
            <Field label="Balance command" htmlFor="loy-cmd">
              <TextInput id="loy-cmd" value={l.command} onChange={(e) => setL({ ...l, command: e.target.value })} />
            </Field>
            <Field label="Points each time" htmlFor="loy-amount">
              <TextInput id="loy-amount" type="number" min={0} max={100000} value={l.pointsPerInterval} onChange={(e) => setL({ ...l, pointsPerInterval: Number(e.target.value) })} />
            </Field>
            <Field label="Every (minutes)" htmlFor="loy-interval">
              <TextInput id="loy-interval" type="number" min={1} max={1440} value={l.intervalMinutes} onChange={(e) => setL({ ...l, intervalMinutes: Number(e.target.value) })} />
            </Field>
          </div>
          <Field label="Counts as active after chatting within (minutes)" htmlFor="loy-active" hint="Twitch does not tell bots who is only watching, so points go to people who chat.">
            <TextInput id="loy-active" type="number" min={1} max={1440} value={l.activeMinutes} onChange={(e) => setL({ ...l, activeMinutes: Number(e.target.value) })} />
          </Field>
          <Toggle checked={l.onlyWhenLive} label="Only while live" onChange={(v) => setL({ ...l, onlyWhenLive: v })} />
          <p className="text-xs text-faint">Moderators can use !addpoints and !removepoints name amount in chat.</p>
          {msg && <Notice tone={msg.ok ? "success" : "danger"} title={msg.ok ? "Saved" : "Not saved"}>{msg.text}</Notice>}
        </div>
      </Card>

      <Card title="Leaderboard" actions={<Button size="sm" variant="danger" disabled={!rows?.length} onClick={() => setConfirmReset(true)}>Reset all</Button>}>
        <TextInput aria-label="Search viewers" placeholder="Search viewers" value={search} onChange={(e) => setSearch(e.target.value)} className="mb-3" />
        {!rows?.length ? (
          <p className="py-6 text-center text-sm text-muted">{search ? "No viewer matches." : "Nobody has points yet."}</p>
        ) : (
          <ol className="divide-y divide-line" aria-label="Leaderboard">
            {rows.map((r, i) => (
              <li key={`${r.platform}-${r.userId}`} className="flex items-center gap-3 py-2 text-sm">
                <span className="w-6 font-mono text-xs text-faint">{i + 1}</span>
                <span className="flex-1 text-fg">{r.displayName}</span>
                <button type="button" className="font-mono tabular-nums hover:text-accent-bright" aria-label={`Change ${r.displayName}'s points`} onClick={() => setEdit({ row: r, value: String(r.points) })}>
                  {r.points.toLocaleString()} {data.loyalty.pointsName}
                </button>
              </li>
            ))}
          </ol>
        )}
      </Card>

      <Dialog
        open={!!edit}
        title={`Points for ${edit?.row.displayName ?? ""}`}
        onClose={() => setEdit(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setEdit(null)}>Cancel</Button>
            <Button
              variant="primary"
              onClick={() => {
                const e = edit!;
                setEdit(null);
                backend.setBotPoints(e.row.platform, e.row.userId, Number(e.value), search || null).then(setRows).catch((err) => setMsg({ ok: false, text: toBackendError(err).message }));
              }}
            >
              Save
            </Button>
          </>
        }
      >
        <Field label="Points" htmlFor="loy-edit">
          <TextInput id="loy-edit" type="number" min={0} value={edit?.value ?? ""} onChange={(e) => setEdit(edit && { ...edit, value: e.target.value })} />
        </Field>
      </Dialog>
      <Dialog
        open={confirmReset}
        title="Reset all points?"
        onClose={() => setConfirmReset(false)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setConfirmReset(false)}>Cancel</Button>
            <Button variant="danger" onClick={() => { setConfirmReset(false); backend.resetBotPoints().then(setRows).catch(() => {}); }}>Reset</Button>
          </>
        }
      >
        <p>Every viewer's balance is deleted. This cannot be undone.</p>
      </Dialog>
    </div>
  );
}
