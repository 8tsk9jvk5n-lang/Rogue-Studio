import { useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Card, Field, Notice, Select, TextArea, TextInput, Toggle } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { FilterRule, ModAction, ModerationConfig, Role } from "../../lib/types";
import { ROLES, type TabProps } from "./shared";

function actionValue(a: ModAction) {
  return a.kind === "timeout" ? `timeout:${a.seconds}` : a.kind;
}
function parseAction(v: string): ModAction {
  if (v.startsWith("timeout:")) return { kind: "timeout", seconds: Number(v.slice(8)) };
  return { kind: v as "delete" | "warn" };
}
const ACTIONS = [
  { value: "delete", label: "Remove the message" },
  { value: "warn", label: "Remove and warn" },
  { value: "timeout:60", label: "Time out 1 minute" },
  { value: "timeout:600", label: "Time out 10 minutes" },
  { value: "timeout:3600", label: "Time out 1 hour" },
];

function RuleEditor({ id, label, description, rule, onChange, children }: { id: string; label: string; description: string; rule: FilterRule; onChange(r: FilterRule): void; children?: React.ReactNode }) {
  const action = actionValue(rule.action);
  const options = ACTIONS.some((a) => a.value === action) ? ACTIONS : [...ACTIONS, { value: action, label: `Time out ${rule.action.kind === "timeout" ? rule.action.seconds : 0} s` }];
  return (
    <section className="space-y-3 border-t border-line pt-4 first:border-0 first:pt-0" aria-label={label}>
      <Toggle checked={rule.enabled} label={label} description={description} onChange={(v) => onChange({ ...rule, enabled: v })} />
      {rule.enabled && (
        <div className="grid gap-3 md:grid-cols-2">
          <Field label="Then" htmlFor={`${id}-action`}>
            <Select id={`${id}-action`} value={action} onChange={(e) => onChange({ ...rule, action: parseAction(e.target.value) })} options={options} />
          </Field>
          <Field label="Never for" htmlFor={`${id}-exempt`} hint="This role and above are not filtered.">
            <Select id={`${id}-exempt`} value={rule.exempt} onChange={(e) => onChange({ ...rule, exempt: e.target.value as Role })} options={ROLES.filter((r) => r.value !== "everyone")} />
          </Field>
          {children}
        </div>
      )}
    </section>
  );
}

const lines = (v: string) => v.split(/\n|,/).map((s) => s.trim()).filter(Boolean);

export function ModerationTab({ data, setData }: TabProps) {
  const { backend } = useReadyApp();
  const [m, setM] = useState<ModerationConfig>(data.moderation);
  const [terms, setTerms] = useState(data.moderation.blockedTerms.join("\n"));
  const [domains, setDomains] = useState(data.moderation.allowedDomains.join("\n"));
  const [msg, setMsg] = useState<{ ok: boolean; text: string } | null>(null);

  async function save() {
    try {
      setData(await backend.setBotModeration({ ...m, blockedTerms: lines(terms), allowedDomains: lines(domains) }));
      setMsg({ ok: true, text: "Moderation saved." });
    } catch (e) {
      setMsg({ ok: false, text: toBackendError(e).message });
    }
  }

  return (
    <Card title="Moderation" description="Filters run before commands. Removing messages and timeouts need the bot signed in as the broadcaster or a moderator." actions={<Button size="sm" variant="primary" onClick={() => void save()}>Save</Button>}>
      <div className="space-y-4">
        <RuleEditor id="terms" label="Blocked words" description="Whole words or phrases, not case-sensitive." rule={m.terms} onChange={(terms) => setM({ ...m, terms })}>
          <div className="md:col-span-2">
            <Field label="Blocked words and phrases" htmlFor="mod-terms" hint="One per line.">
              <TextArea id="mod-terms" rows={4} value={terms} onChange={(e) => setTerms(e.target.value)} />
            </Field>
          </div>
        </RuleEditor>
        <RuleEditor id="links" label="Links" description="Moderators can allow one link with !permit name." rule={m.links} onChange={(links) => setM({ ...m, links })}>
          <Field label="Allowed sites" htmlFor="mod-domains" hint="One per line; their subdomains are allowed too.">
            <TextArea id="mod-domains" rows={3} value={domains} onChange={(e) => setDomains(e.target.value)} />
          </Field>
          <Field label="!permit lasts (seconds)" htmlFor="mod-permit">
            <TextInput id="mod-permit" type="number" min={10} max={3600} value={m.permitSeconds} onChange={(e) => setM({ ...m, permitSeconds: Number(e.target.value) })} />
          </Field>
        </RuleEditor>
        <RuleEditor id="caps" label="Too many capitals" description="Shouting in long messages." rule={m.caps} onChange={(caps) => setM({ ...m, caps })}>
          <Field label="Over this share of capitals (%)" htmlFor="mod-caps-pct">
            <TextInput id="mod-caps-pct" type="number" min={1} max={100} value={m.capsMaxPercent} onChange={(e) => setM({ ...m, capsMaxPercent: Number(e.target.value) })} />
          </Field>
          <Field label="In messages with at least this many letters" htmlFor="mod-caps-len">
            <TextInput id="mod-caps-len" type="number" min={1} max={500} value={m.capsMinLength} onChange={(e) => setM({ ...m, capsMinLength: Number(e.target.value) })} />
          </Field>
        </RuleEditor>
        <Field label="Warning message" htmlFor="mod-warning" hint="Posted with “Remove and warn”. {user} and {reason} are filled in.">
          <TextInput id="mod-warning" maxLength={300} value={m.warning} onChange={(e) => setM({ ...m, warning: e.target.value })} />
        </Field>
        {msg && <Notice tone={msg.ok ? "success" : "danger"} title={msg.ok ? "Saved" : "Not saved"}>{msg.text}</Notice>}
      </div>
    </Card>
  );
}
