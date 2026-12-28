import { Gift, Trophy } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, Field, Notice, Select, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { Giveaway, GiveawayInput, Role } from "../../lib/types";
import { ROLES, roleLabel, type TabProps } from "./shared";
import { keepSame, whileVisible } from "../../lib/visible";

export function GiveawaysTab({ data, setData }: TabProps) {
  const { backend } = useReadyApp();
  const [form, setForm] = useState<GiveawayInput>({ title: "", keyword: "join", entryCost: 0, minRole: "everyone" });
  const [list, setList] = useState<Giveaway[]>([]);
  const [error, setError] = useState<string | null>(null);
  const open = list.find((g) => g.status === "open") ?? null;

  // Entries arrive from chat: refresh every 2 s while one is open.
  useEffect(() => {
    const load = () => backend.listGiveaways().then((l) => setList((old) => keepSame(old, l))).catch(() => {});
    void load();
    if (!data.giveaway) return;
    return whileVisible(load, 2000);
  }, [backend, data.giveaway]);

  async function run<T>(fn: () => Promise<T>, then: (v: T) => void) {
    setError(null);
    try {
      then(await fn());
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  const current = open ?? list[0] ?? null;

  return (
    <div className="grid gap-4 xl:grid-cols-[22rem_1fr]">
      <Card title="New giveaway" description="Viewers enter by typing the keyword. Only one giveaway can be open.">
        <form
          className="space-y-3"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            void run(() => backend.startGiveaway(form), (d) => { setData(d); void backend.listGiveaways().then(setList); });
          }}
        >
          <Field label="Prize" htmlFor="ga-title">
            <TextInput id="ga-title" value={form.title} maxLength={100} placeholder="A game key" onChange={(e) => setForm({ ...form, title: e.target.value })} />
          </Field>
          <Field label="Keyword" htmlFor="ga-keyword" hint={`Viewers type !${form.keyword.replace(/^!/, "") || "join"}`}>
            <TextInput id="ga-keyword" value={form.keyword} onChange={(e) => setForm({ ...form, keyword: e.target.value })} />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Entry cost (points)" htmlFor="ga-cost">
              <TextInput id="ga-cost" type="number" min={0} value={form.entryCost} onChange={(e) => setForm({ ...form, entryCost: Number(e.target.value) })} />
            </Field>
            <Field label="Who can enter" htmlFor="ga-role">
              <Select id="ga-role" value={form.minRole} onChange={(e) => setForm({ ...form, minRole: e.target.value as Role })} options={ROLES.filter((r) => r.value !== "broadcaster")} />
            </Field>
          </div>
          <Button type="submit" variant="primary" icon={<Gift className="size-4" />} disabled={!!open || !form.title.trim()} title={open ? "Close the open giveaway first." : undefined}>
            Open giveaway
          </Button>
        </form>
        {error && <Notice tone="danger" title="Something went wrong" className="mt-3">{error}</Notice>}
      </Card>

      <div className="space-y-4">
        {current ? (
          <Card
            title={current.title}
            description={`!${current.keyword} · ${roleLabel(current.minRole)}${current.entryCost ? ` · ${current.entryCost} points` : ""} · ${current.entries.length} entered`}
            actions={
              <>
                {current.status === "open" ? <Badge tone="success">Open</Badge> : <Badge>Closed</Badge>}
                {current.status === "open" && (
                  <Button size="sm" onClick={() => void run(() => backend.closeGiveaway(current.id), (l) => { setList(l); void backend.getBot().then(setData); })}>
                    Close entries
                  </Button>
                )}
                <Button size="sm" variant="primary" icon={<Trophy className="size-3.5" />} disabled={!current.entries.some((e) => e.winnerRank == null)} onClick={() => void run(() => backend.drawGiveaway(current.id), setList)}>
                  Draw winner
                </Button>
              </>
            }
          >
            {current.entries.some((e) => e.winnerRank != null) && (
              <div className="mb-3 space-y-1" aria-label="Winners">
                {current.entries
                  .filter((e) => e.winnerRank != null)
                  .sort((a, b) => a.winnerRank! - b.winnerRank!)
                  .map((e) => (
                    <p key={e.userId} className="text-sm text-success">
                      <Trophy className="mr-1 inline size-3.5" aria-hidden /> #{e.winnerRank} {e.displayName}
                    </p>
                  ))}
              </div>
            )}
            {current.entries.length === 0 ? (
              <p className="text-sm text-muted">No entries yet.</p>
            ) : (
              <ul className="flex flex-wrap gap-1.5" aria-label="Entries">
                {current.entries.map((e) => (
                  <li key={e.userId}>
                    <Badge tone={e.winnerRank ? "success" : "neutral"}>{e.displayName}</Badge>
                  </li>
                ))}
              </ul>
            )}
            <p className="mt-3 text-xs text-faint">Winners are drawn at random from entrants who haven't won, and announced in chat when the bot is signed in.</p>
          </Card>
        ) : (
          <Card>
            <p className="py-6 text-center text-sm text-muted">No giveaways yet.</p>
          </Card>
        )}
        {list.filter((g) => g.id !== current?.id).length > 0 && (
          <Card title="Earlier giveaways">
            <ul className="divide-y divide-line text-sm">
              {list.filter((g) => g.id !== current?.id).map((g) => (
                <li key={g.id} className="flex items-center gap-3 py-2">
                  <span className="flex-1">{g.title}</span>
                  <span className="text-xs text-muted">{g.entries.length} entered · {g.entries.filter((e) => e.winnerRank).map((e) => e.displayName).join(", ") || "no winner"}</span>
                  <Button size="sm" variant="ghost" onClick={() => void run(() => backend.deleteGiveaway(g.id), setList)}>Delete</Button>
                </li>
              ))}
            </ul>
          </Card>
        )}
      </div>
    </div>
  );
}
