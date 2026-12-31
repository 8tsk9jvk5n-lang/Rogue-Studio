import { FolderOpen } from "lucide-react";
import { useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, Field, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";

/** "logo.png" for C:\Users\you\logo.png. */
export const fileName = (path: string) => path.split(/[\\/]/).pop() || path;
/** "logo" for the same file: a good name for the layer. */
export const fileTitle = (path: string) => fileName(path).replace(/\.[^.]+$/, "").slice(0, 64);

/** A file on this computer: choose it with the button, or type where it is. */
export function FileField({ id, label, kind, value, onChange, onPick, hint, disabled }: {
  id: string;
  label: string;
  kind: "image" | "media";
  value: string;
  /** While typing. */
  onChange: (path: string) => void;
  /** Chosen with the button, or done typing. */
  onPick?: (path: string) => void;
  hint?: string;
  disabled?: boolean;
}) {
  const { backend } = useReadyApp();
  const [error, setError] = useState<string | null>(null);

  async function choose() {
    setError(null);
    try {
      const path = await backend.pickFile(kind);
      if (!path) return;
      onChange(path);
      onPick?.(path);
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  return (
    <Field label={label} htmlFor={id} hint={hint} error={error}>
      <div className="flex gap-2">
        <div className="min-w-0 flex-1">
          <TextInput
            id={id}
            value={value}
            disabled={disabled}
            title={value}
            placeholder="No file chosen"
            onChange={(e) => onChange(e.target.value)}
            onBlur={() => value.trim() && onPick?.(value.trim())}
          />
        </div>
        <Button icon={<FolderOpen className="size-3.5" />} disabled={disabled} aria-label={`Choose ${label.toLowerCase()}`} onClick={choose}>
          Choose…
        </Button>
      </div>
    </Field>
  );
}
