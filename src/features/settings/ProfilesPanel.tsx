import { Copy, Pencil, Plus, Trash2 } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, Dialog, Field, Select, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import { resolutionLabel } from "../../lib/format";
import type { Profile, ProfileTemplateId } from "../../lib/types";
import { TEMPLATE_META, TEMPLATE_ORDER } from "./templates";

type DialogState =
  | { kind: "create" }
  | { kind: "rename"; profile: Profile }
  | { kind: "duplicate"; profile: Profile }
  | { kind: "delete"; profile: Profile }
  | null;

export function ProfilesPanel() {
  const app = useReadyApp();
  const [dialog, setDialog] = useState<DialogState>(null);
  const [name, setName] = useState("");
  const [template, setTemplate] = useState<ProfileTemplateId>("standard");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [rowError, setRowError] = useState<string | null>(null);

  function open(d: Exclude<DialogState, null>) {
    setError(null);
    setName(d.kind === "rename" ? d.profile.name : d.kind === "duplicate" ? `${d.profile.name} copy` : "");
    setTemplate("standard");
    setDialog(d);
  }

  async function submit(e?: FormEvent) {
    e?.preventDefault();
    if (!dialog) return;
    setBusy(true);
    setError(null);
    try {
      if (dialog.kind === "create") await app.createProfile(name, template);
      if (dialog.kind === "rename") await app.renameProfile(dialog.profile.id, name);
      if (dialog.kind === "duplicate") await app.duplicateProfile(dialog.profile.id, name);
      if (dialog.kind === "delete") await app.deleteProfile(dialog.profile.id);
      setDialog(null);
    } catch (err) {
      setError(toBackendError(err).message);
    } finally {
      setBusy(false);
    }
  }

  async function activate(id: string) {
    setRowError(null);
    try {
      await app.setActiveProfile(id);
    } catch (e) {
      setRowError(toBackendError(e).message);
    }
  }

  const titles = { create: "New profile", rename: "Rename profile", duplicate: "Duplicate profile", delete: "Delete profile" };
  const onlyOne = app.state.profiles.length <= 1;

  return (
    <Card
      title="Profiles"
      description="A profile is a complete set of output settings. Switch profiles to change resolution, frame rate and recording preferences in one step."
      actions={<Button variant="primary" size="sm" icon={<Plus className="size-3.5" />} onClick={() => open({ kind: "create" })}>New profile</Button>}
    >
      {rowError && <p role="alert" className="mb-3 text-sm text-danger">{rowError}</p>}
      <ul aria-label="Profiles" className="divide-y divide-line rounded-md border border-line">
        {app.state.profiles.map((p) => {
          const active = p.id === app.activeProfile?.id;
          const v = p.settings.video;
          return (
            <li key={p.id} className="flex items-center gap-3 px-3 py-2.5">
              <div className="min-w-0 flex-1">
                <p className="flex items-center gap-2 text-sm font-medium">
                  <span className="truncate">{p.name}</span>
                  {active && <Badge tone="accent">Active</Badge>}
                </p>
                <p className="text-xs text-muted">
                  {resolutionLabel(v.outputWidth, v.outputHeight)} · {v.fps} fps
                </p>
              </div>
              {!active && <Button size="sm" onClick={() => activate(p.id)}>Use</Button>}
              <Button size="sm" variant="ghost" aria-label={`Rename ${p.name}`} onClick={() => open({ kind: "rename", profile: p })}><Pencil className="size-3.5" /></Button>
              <Button size="sm" variant="ghost" aria-label={`Duplicate ${p.name}`} onClick={() => open({ kind: "duplicate", profile: p })}><Copy className="size-3.5" /></Button>
              <Button
                size="sm"
                variant="ghost"
                aria-label={`Delete ${p.name}`}
                disabled={onlyOne}
                title={onlyOne ? "Rogue Studio needs at least one profile." : undefined}
                onClick={() => open({ kind: "delete", profile: p })}
              >
                <Trash2 className="size-3.5" />
              </Button>
            </li>
          );
        })}
      </ul>

      <Dialog
        open={dialog !== null}
        title={dialog ? titles[dialog.kind] : ""}
        onClose={() => setDialog(null)}
        footer={
          <>
            <Button variant="ghost" onClick={() => setDialog(null)}>Cancel</Button>
            <Button variant={dialog?.kind === "delete" ? "danger" : "primary"} busy={busy} onClick={() => submit()}>
              {dialog?.kind === "delete" ? "Delete" : dialog?.kind === "create" ? "Create" : "Save"}
            </Button>
          </>
        }
      >
        {dialog?.kind === "delete" ? (
          <p className="text-muted">
            Delete <span className="font-medium text-fg">{dialog.profile.name}</span>? Its settings cannot be recovered.
            {dialog.profile.id === app.activeProfile?.id && " Another profile will become active."}
          </p>
        ) : (
          <form onSubmit={submit} className="space-y-4">
            <Field label="Name" htmlFor="profile-name" error={error}>
              <TextInput id="profile-name" value={name} maxLength={64} onChange={(e) => setName(e.target.value)} />
            </Field>
            {dialog?.kind === "create" && (
              <Field label="Start from" htmlFor="profile-template" hint={TEMPLATE_META[template].description}>
                <Select
                  id="profile-template"
                  value={template}
                  onChange={(e) => setTemplate(e.target.value as ProfileTemplateId)}
                  options={TEMPLATE_ORDER.map((t) => ({ value: t, label: TEMPLATE_META[t].label }))}
                />
              </Field>
            )}
          </form>
        )}
        {dialog?.kind === "delete" && error && <p role="alert" className="text-sm text-danger">{error}</p>}
      </Dialog>
    </Card>
  );
}
