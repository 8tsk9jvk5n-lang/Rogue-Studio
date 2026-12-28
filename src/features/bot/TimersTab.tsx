import { Pencil, Plus, Trash2 } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, Dialog, Field, Notice, TextArea, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { BotTimer, BotTimerInput } from "../../lib/types";
import type { TabProps } from "./shared";

const BLANK: BotTimerInput = { name: "", message: "", intervalMinutes: 15, minLines: 5, onlyWhenLive: true, enabled: true };

export function TimersTab({ data, setData }: TabProps) {
  const { backend } = useReadyApp();
  const [editing, setEditing] = useState<BotTimer | "new" | null>(null);
  const [form, setForm] = useState<BotTimerInput>(BLANK);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!editing) return;
    const { id: _id, ...rest } = editing === "new" ? { id: "", ...BLANK } : editing;
    setForm(rest);
    setError(null);
  }, [editing]);

  async function save(e: FormEvent) {
    e.preventDefault();
    try {
      setData(editing === "new" ? await backend.createBotTimer(form) : await backend.updateBotTimer((editing as BotTimer).id, form));
      setEditing(null);
    } catch (err) {
      setError(toBackendError(err).message);
    }
  }

  return (
    <Card
      title="Timers"
      description="Messages the bot posts on a schedule, only after enough chat has happened, so a quiet chat doesn't fill up with bot posts."
      actions={<Button size="sm" variant="primary" icon={<Plus className="size-3.5" />} onClick={() => setEditing("new")}>Add timer</Button>}
    >
      {data.timers.length === 0 ? (
        <p className="py-6 text-center text-sm text-muted">No timers yet.</p>
      ) : (
        <ul className="divide-y divide-line" aria-label="Timers">
          {data.timers.map((t) => (
            <li key={t.id} aria-label={t.name} className="flex items-start gap-3 py-3">
              <div className="min-w-0 flex-1">
                <p className="text-sm font-medium text-fg">
                  {t.name} {!t.enabled && <Badge>Off</Badge>}
                </p>
                <p className="mt-0.5 text-sm break-words text-muted">{t.message}</p>
                <p className="mt-1 text-xs text-faint">
                  Every {t.intervalMinutes} min · after {t.minLines} chat message{t.minLines === 1 ? "" : "s"} · {t.onlyWhenLive ? "only while live" : "also offline"}
                </p>
              </div>
              <Button size="sm" variant="ghost" aria-label={`Edit ${t.name}`} icon={<Pencil className="size-3.5" />} onClick={() => setEditing(t)} />
              <Button size="sm" variant="ghost" aria-label={`Delete ${t.name}`} icon={<Trash2 className="size-3.5" />} onClick={() => backend.deleteBotTimer(t.id).then(setData).catch((e) => setError(toBackendError(e).message))} />
            </li>
          ))}
        </ul>
      )}
      <Dialog
        open={!!editing}
        title={editing === "new" ? "Add timer" : "Edit timer"}
        onClose={() => setEditing(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setEditing(null)}>Cancel</Button>
            <Button variant="primary" type="submit" form="timer-form">Save</Button>
          </>
        }
      >
        <form id="timer-form" onSubmit={save} className="space-y-4">
          <Field label="Name" htmlFor="timer-name">
            <TextInput id="timer-name" value={form.name} placeholder="Socials" onChange={(e) => setForm({ ...form, name: e.target.value })} />
          </Field>
          <Field label="Message" htmlFor="timer-message" hint="The same variables as commands work here, e.g. {uptime} and {channel}.">
            <TextArea id="timer-message" rows={3} maxLength={500} value={form.message} onChange={(e) => setForm({ ...form, message: e.target.value })} />
          </Field>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Every (minutes)" htmlFor="timer-interval">
              <TextInput id="timer-interval" type="number" min={1} max={1440} value={form.intervalMinutes} onChange={(e) => setForm({ ...form, intervalMinutes: Number(e.target.value) })} />
            </Field>
            <Field label="Chat messages in between" htmlFor="timer-lines">
              <TextInput id="timer-lines" type="number" min={0} max={1000} value={form.minLines} onChange={(e) => setForm({ ...form, minLines: Number(e.target.value) })} />
            </Field>
          </div>
          <Toggle checked={form.onlyWhenLive} label="Only while live" description="Uses Rogue Studio's own Go Live state." onChange={(v) => setForm({ ...form, onlyWhenLive: v })} />
          <Toggle checked={form.enabled} label="Enabled" onChange={(v) => setForm({ ...form, enabled: v })} />
          {error && <Notice tone="danger" title="Not saved">{error}</Notice>}
        </form>
      </Dialog>
    </Card>
  );
}
