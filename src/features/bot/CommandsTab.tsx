import { Pencil, Plus, Trash2 } from "lucide-react";
import { useEffect, useState, type FormEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Card, Dialog, Field, Notice, Select, TextArea, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { BotCommand, BotCommandInput, Role } from "../../lib/types";
import { ROLES, roleLabel, type TabProps } from "./shared";

const BLANK: BotCommandInput = { name: "", aliases: [], response: "", permission: "everyone", globalCooldown: 5, userCooldown: 15, cooldownPerPlatform: false, enabled: true };

export const VARIABLES = "{user} sender · {touser} first word or sender · {args} everything after the command · {1}…{9} single words · {count} times used · {points} · {pointsname} · {uptime} · {channel} · {random} or {random:1-6}";

export function CommandsTab({ data, setData }: TabProps) {
  const { backend, isPro } = useReadyApp();
  const [editing, setEditing] = useState<BotCommand | "new" | null>(null);
  const [form, setForm] = useState<BotCommandInput>(BLANK);
  const [aliases, setAliases] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  useEffect(() => {
    if (!editing) return;
    const src = editing === "new" ? BLANK : editing;
    setForm({ name: src.name, aliases: src.aliases, response: src.response, permission: src.permission, globalCooldown: src.globalCooldown, userCooldown: src.userCooldown, cooldownPerPlatform: src.cooldownPerPlatform, enabled: src.enabled });
    setAliases(src.aliases.map((a) => `!${a}`).join(" "));
    setError(null);
  }, [editing]);

  async function save(e: FormEvent) {
    e.preventDefault();
    setBusy(true);
    setError(null);
    const input = { ...form, aliases: aliases.split(/[\s,]+/).filter(Boolean) };
    try {
      setData(editing === "new" ? await backend.createBotCommand(input) : await backend.updateBotCommand((editing as BotCommand).id, input));
      setEditing(null);
    } catch (err) {
      setError(toBackendError(err).message);
    } finally {
      setBusy(false);
    }
  }

  async function act(fn: () => Promise<typeof data>) {
    try {
      setData(await fn());
    } catch (err) {
      setError(toBackendError(err).message);
    }
  }

  return (
    <div className="space-y-4">
      <Card
        title="Commands"
        description={`Viewers type !name in chat. Built in: ${data.builtins.map((b) => `!${b}`).join(", ")} (a command with the same name replaces the built-in).`}
        actions={<Button size="sm" variant="primary" icon={<Plus className="size-3.5" />} onClick={() => setEditing("new")}>Add command</Button>}
      >
        {error && !editing && <Notice tone="danger" title="Not saved" className="mb-3">{error}</Notice>}
        {data.commands.length === 0 ? (
          <p className="py-6 text-center text-sm text-muted">No commands yet. Add one such as !discord or !socials.</p>
        ) : (
          <table className="w-full text-left text-sm" aria-label="Commands">
            <thead className="text-xs text-faint">
              <tr>
                <th className="pb-2 font-medium">Command</th>
                <th className="pb-2 font-medium">Response</th>
                <th className="pb-2 font-medium">Who</th>
                <th className="pb-2 font-medium">Used</th>
                <th className="pb-2 font-medium">On</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {data.commands.map((c) => (
                <tr key={c.id} className="border-t border-line align-top">
                  <td className="py-2 pr-3 font-mono text-xs text-fg">
                    !{c.name}
                    {c.aliases.length > 0 && <span className="block text-faint">{c.aliases.map((a) => `!${a}`).join(" ")}</span>}
                  </td>
                  <td className="max-w-md py-2 pr-3 break-words text-muted">{c.response}</td>
                  <td className="py-2 pr-3 text-xs whitespace-nowrap">{roleLabel(c.permission)}</td>
                  <td className="py-2 pr-3 font-mono text-xs">{c.uses}</td>
                  <td className="py-2 pr-3">
                    <input
                      type="checkbox"
                      aria-label={`Enable !${c.name}`}
                      checked={c.enabled}
                      onChange={(e) => void act(() => backend.updateBotCommand(c.id, { ...c, enabled: e.target.checked }))}
                    />
                  </td>
                  <td className="py-2 whitespace-nowrap">
                    <Button size="sm" variant="ghost" aria-label={`Edit !${c.name}`} icon={<Pencil className="size-3.5" />} onClick={() => setEditing(c)} />
                    <Button size="sm" variant="ghost" aria-label={`Delete !${c.name}`} icon={<Trash2 className="size-3.5" />} onClick={() => void act(() => backend.deleteBotCommand(c.id))} />
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Card>

      <Dialog
        open={!!editing}
        title={editing === "new" ? "Add command" : `Edit !${(editing as BotCommand | null)?.name ?? ""}`}
        onClose={() => setEditing(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setEditing(null)}>Cancel</Button>
            <Button variant="primary" type="submit" form="command-form" busy={busy}>Save</Button>
          </>
        }
      >
        <form id="command-form" onSubmit={save} className="space-y-4">
          <Field label="Command" htmlFor="cmd-name" hint="Without spaces; the ! is added for you.">
            <TextInput id="cmd-name" value={form.name} placeholder="!discord" onChange={(e) => setForm({ ...form, name: e.target.value })} />
          </Field>
          <Field label="Response" htmlFor="cmd-response" hint={VARIABLES}>
            <TextArea id="cmd-response" rows={3} maxLength={500} value={form.response} onChange={(e) => setForm({ ...form, response: e.target.value })} />
          </Field>
          <Field label="Who can use it" htmlFor="cmd-perm">
            <Select id="cmd-perm" value={form.permission} onChange={(e) => setForm({ ...form, permission: e.target.value as Role })} options={ROLES} />
          </Field>
          {isPro && (
            <>
              <Field label="Aliases" htmlFor="cmd-aliases" hint="Other names, separated by spaces.">
                <TextInput id="cmd-aliases" value={aliases} placeholder="!dc !server" onChange={(e) => setAliases(e.target.value)} />
              </Field>
              <div className="grid grid-cols-2 gap-3">
                <Field label="Cooldown for everyone (s)" htmlFor="cmd-gcd">
                  <TextInput id="cmd-gcd" type="number" min={0} max={86400} value={form.globalCooldown} onChange={(e) => setForm({ ...form, globalCooldown: Number(e.target.value) })} />
                </Field>
                <Field label="Cooldown per viewer (s)" htmlFor="cmd-ucd">
                  <TextInput id="cmd-ucd" type="number" min={0} max={86400} value={form.userCooldown} onChange={(e) => setForm({ ...form, userCooldown: Number(e.target.value) })} />
                </Field>
              </div>
              <Toggle
                checked={form.cooldownPerPlatform}
                label="Separate cooldown on each platform"
                onChange={(v) => setForm({ ...form, cooldownPerPlatform: v })}
              />
              <p className="text-xs text-faint">
                {form.cooldownPerPlatform
                  ? "The command can answer on Twitch and YouTube at the same time; the cooldown counts on each platform."
                  : "One cooldown across all connected chats."}{" "}
                Moderators and the broadcaster skip cooldowns.
              </p>
            </>
          )}
          <Toggle checked={form.enabled} label="Enabled" onChange={(v) => setForm({ ...form, enabled: v })} />
          {error && <Notice tone="danger" title="Not saved">{error}</Notice>}
        </form>
      </Dialog>
    </div>
  );
}
