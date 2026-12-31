import { CircleAlert, CircleCheck, Info, LoaderCircle, TriangleAlert, X } from "lucide-react";
import {
  useEffect,
  useId,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type SelectHTMLAttributes,
  type TextareaHTMLAttributes,
} from "react";

export function cx(...c: (string | false | null | undefined)[]) {
  return c.filter(Boolean).join(" ");
}

// ---------------------------------------------------------------- Button

type Variant = "primary" | "secondary" | "ghost" | "danger";

const variants: Record<Variant, string> = {
  primary: "bg-accent text-white hover:bg-accent-bright disabled:bg-accent/40",
  secondary: "bg-panel-2 text-fg border border-line-strong hover:border-faint hover:bg-panel-3",
  ghost: "text-muted hover:text-fg hover:bg-panel-2",
  danger: "bg-danger/15 text-danger border border-danger/30 hover:bg-danger/25",
};

export function Button({
  variant = "secondary",
  size = "md",
  busy,
  icon,
  className,
  children,
  disabled,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: Variant;
  size?: "sm" | "md";
  busy?: boolean;
  icon?: ReactNode;
}) {
  return (
    <button
      type="button"
      {...rest}
      disabled={disabled || busy}
      aria-busy={busy || undefined}
      className={cx(
        "inline-flex items-center justify-center gap-2 rounded-md font-medium whitespace-nowrap transition-colors",
        "disabled:cursor-not-allowed disabled:opacity-60",
        size === "sm" ? "h-7 px-2.5 text-xs" : "h-9 px-3.5 text-sm",
        variants[variant],
        className,
      )}
    >
      {busy ? <LoaderCircle className="size-4 animate-spin" aria-hidden /> : icon}
      {children}
    </button>
  );
}

// ---------------------------------------------------------------- Layout

export function Card({ title, description, actions, children, className }: {
  title?: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  return (
    <section className={cx("rounded-lg border border-line bg-panel", className)}>
      {(title || actions) && (
        <header className="flex items-start justify-between gap-4 border-b border-line px-4 py-3">
          <div className="min-w-0">
            {title && <h2 className="text-sm font-semibold text-fg">{title}</h2>}
            {description && <p className="mt-0.5 text-xs text-muted">{description}</p>}
          </div>
          {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
        </header>
      )}
      <div className="p-4">{children}</div>
    </section>
  );
}

export function PageHeader({ title, description, actions }: { title: string; description?: ReactNode; actions?: ReactNode }) {
  return (
    <div className="mb-5 flex items-end justify-between gap-4">
      <div>
        <h1 className="text-lg font-semibold tracking-tight text-fg">{title}</h1>
        {description && <p className="mt-1 max-w-3xl text-sm text-muted">{description}</p>}
      </div>
      {actions && <div className="flex items-center gap-2">{actions}</div>}
    </div>
  );
}

// ---------------------------------------------------------------- Status

type Tone = "neutral" | "accent" | "success" | "warning" | "danger";

const badgeTones: Record<Tone, string> = {
  neutral: "bg-panel-3 text-muted",
  accent: "bg-accent-soft text-accent-bright",
  success: "bg-success/12 text-success",
  warning: "bg-warning/12 text-warning",
  danger: "bg-danger/12 text-danger",
};

export function Badge({ tone = "neutral", children, className }: { tone?: Tone; children: ReactNode; className?: string }) {
  return (
    <span className={cx("inline-flex items-center gap-1 rounded px-1.5 py-0.5 text-[11px] font-medium", badgeTones[tone], className)}>
      {children}
    </span>
  );
}

export function StatusDot({ tone }: { tone: Tone }) {
  const c = { neutral: "bg-faint", accent: "bg-accent", success: "bg-success", warning: "bg-warning", danger: "bg-danger" }[tone];
  return <span aria-hidden className={cx("inline-block size-2 shrink-0 rounded-full", c)} />;
}

const noticeStyle: Record<"info" | "success" | "warning" | "danger", [string, typeof Info]> = {
  info: ["border-line-strong bg-panel-2 text-muted", Info],
  success: ["border-success/30 bg-success/8 text-success", CircleCheck],
  warning: ["border-warning/30 bg-warning/8 text-warning", TriangleAlert],
  danger: ["border-danger/30 bg-danger/8 text-danger", CircleAlert],
};

export function Notice({ tone = "info", title, children, className }: {
  tone?: keyof typeof noticeStyle;
  title?: ReactNode;
  children?: ReactNode;
  className?: string;
}) {
  const [cls, Icon] = noticeStyle[tone];
  return (
    <div role={tone === "danger" ? "alert" : "status"} className={cx("flex gap-3 rounded-md border px-3 py-2.5 text-sm", cls, className)}>
      <Icon className="mt-0.5 size-4 shrink-0" aria-hidden />
      <div className="min-w-0">
        {title && <p className="font-medium text-fg">{title}</p>}
        {children && <div className={cx(title ? "mt-0.5" : "", "text-muted")}>{children}</div>}
      </div>
    </div>
  );
}

export function Spinner({ label }: { label: string }) {
  return (
    <div className="flex items-center gap-2 text-sm text-muted" role="status">
      <LoaderCircle className="size-4 animate-spin" aria-hidden />
      {label}
    </div>
  );
}

// ---------------------------------------------------------------- Forms

export function Field({ label, hint, error, children, htmlFor }: {
  label: ReactNode;
  hint?: ReactNode;
  error?: string | null;
  children: ReactNode;
  htmlFor?: string;
}) {
  return (
    <div className="flex flex-col gap-1.5">
      <label htmlFor={htmlFor} className="text-xs font-medium text-fg">
        {label}
      </label>
      {children}
      {error ? <p className="text-xs text-danger">{error}</p> : hint ? <p className="text-xs text-muted">{hint}</p> : null}
    </div>
  );
}

/**
 * Applies default height and width unless the caller sets its own. Avoids
 * two conflicting utilities (e.g. w-full and w-36) where CSS order, not the
 * caller, would decide the winner.
 */
function sized(className?: string) {
  const c = className ?? "";
  return cx(!/(^|\s)h-/.test(c) && "h-9", !/(^|\s)w-/.test(c) && "w-full", c);
}

const inputBase =
  "rounded-md border border-line-strong bg-bg px-3 text-sm text-fg placeholder:text-faint " +
  "focus:border-accent focus:outline-none disabled:opacity-60";

export function TextArea(props: TextareaHTMLAttributes<HTMLTextAreaElement>) {
  return <textarea {...props} className={cx(inputBase, "w-full py-2", props.className)} />;
}

export function TextInput(props: InputHTMLAttributes<HTMLInputElement>) {
  return props.type === "number" ? <NumberInput {...props} /> : <PlainInput {...props} />;
}

/**
 * What's typed stays as typed until you leave the box. Otherwise an emptied
 * box jumps to 0 at once, and "2500" becomes "02500".
 */
function NumberInput(props: InputHTMLAttributes<HTMLInputElement>) {
  const [typed, setTyped] = useState<string | null>(null);
  return (
    <PlainInput
      {...props}
      value={typed ?? props.value}
      onChange={(e) => {
        setTyped(e.target.value);
        props.onChange?.(e);
      }}
      onBlur={(e) => {
        setTyped(null);
        props.onBlur?.(e);
      }}
    />
  );
}

function PlainInput(props: InputHTMLAttributes<HTMLInputElement>) {
  return <input {...props} className={cx(inputBase, sized(props.className))} />;
}

export function Select({ options, ...props }: SelectHTMLAttributes<HTMLSelectElement> & {
  /** Options with the same `group` next to each other get its heading. */
  options: readonly { value: string; label: string; disabled?: boolean; group?: string }[];
}) {
  const option = (o: (typeof options)[number]) => (
    <option key={`${o.group ?? ""}/${o.value}`} value={o.value} disabled={o.disabled}>
      {o.label}
    </option>
  );
  const groups = [...new Set(options.map((o) => o.group))];
  return (
    <select {...props} className={cx(inputBase, "pr-8", sized(props.className))}>
      {groups.map((g) => {
        const own = options.filter((o) => o.group === g).map(option);
        return g === undefined ? own : <optgroup key={g} label={g}>{own}</optgroup>;
      })}
    </select>
  );
}

export function Toggle({ checked, onChange, label, description, disabled, hideLabel }: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  description?: string;
  disabled?: boolean;
  /** Keep the label for screen readers only. */
  hideLabel?: boolean;
}) {
  const id = useId();
  return (
    <div className="flex items-start justify-between gap-6">
      <div className={hideLabel ? "sr-only" : undefined}>
        <label htmlFor={id} className="text-sm font-medium text-fg">
          {label}
        </label>
        {description && <p className="mt-0.5 text-xs text-muted">{description}</p>}
      </div>
      <button
        id={id}
        type="button"
        role="switch"
        aria-checked={checked}
        disabled={disabled}
        onClick={() => onChange(!checked)}
        className={cx(
          "relative mt-0.5 h-5 w-9 shrink-0 rounded-full transition-colors disabled:opacity-50",
          checked ? "bg-accent" : "bg-line-strong",
        )}
      >
        <span className={cx("absolute top-0.5 left-0 size-4 rounded-full bg-white transition-transform", checked ? "translate-x-4.5" : "translate-x-0.5")} />
      </button>
    </div>
  );
}

export function Segmented<T extends string>({ value, onChange, options, label }: {
  value: T;
  onChange: (v: T) => void;
  options: readonly { value: T; label: string }[];
  label: string;
}) {
  return (
    <div role="radiogroup" aria-label={label} className="inline-flex rounded-md border border-line-strong bg-bg p-0.5">
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="radio"
          aria-checked={value === o.value}
          onClick={() => onChange(o.value)}
          className={cx(
            "h-7 rounded px-3 text-xs font-medium transition-colors",
            value === o.value ? "bg-accent text-white" : "text-muted hover:text-fg",
          )}
        >
          {o.label}
        </button>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------- Dialog

export function Dialog({ open, title, onClose, children, footer }: {
  open: boolean;
  title: string;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
}) {
  const ref = useRef<HTMLDivElement>(null);
  // Held in a ref so a new onClose identity on re-render does not re-run the
  // focus effect (which would steal focus while the user types).
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  useEffect(() => {
    if (!open) return;
    const prev = document.activeElement as HTMLElement | null;
    const body = ref.current?.querySelector<HTMLElement>("[data-dialog-body] input, [data-dialog-body] select");
    (body ?? ref.current?.querySelector<HTMLElement>("footer button:last-child"))?.focus();
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onCloseRef.current();
    window.addEventListener("keydown", onKey);
    return () => {
      window.removeEventListener("keydown", onKey);
      prev?.focus();
    };
  }, [open]);
  if (!open) return null;
  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 p-4" onMouseDown={onClose}>
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onMouseDown={(e) => e.stopPropagation()}
        className="flex max-h-[calc(100vh-2rem)] w-full max-w-md flex-col rounded-lg border border-line-strong bg-panel shadow-2xl"
      >
        <header className="flex shrink-0 items-center justify-between border-b border-line px-4 py-3">
          <h2 className="text-sm font-semibold">{title}</h2>
          <button type="button" onClick={onClose} aria-label="Close" className="rounded p-1 text-muted hover:bg-panel-2 hover:text-fg">
            <X className="size-4" />
          </button>
        </header>
        <div data-dialog-body className="min-h-0 flex-1 space-y-4 overflow-y-auto p-4 text-sm">{children}</div>
        {footer && <footer className="flex shrink-0 justify-end gap-2 border-t border-line px-4 py-3">{footer}</footer>}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------- Key/value

export function KeyValue({ rows }: { rows: [ReactNode, ReactNode][] }) {
  return (
    <dl className="grid grid-cols-[minmax(8rem,auto)_1fr] gap-x-6 gap-y-2 text-sm">
      {rows.map(([k, v], i) => (
        <div key={i} className="contents">
          <dt className="text-muted">{k}</dt>
          <dd className="min-w-0 break-words text-fg">{v}</dd>
        </div>
      ))}
    </dl>
  );
}
