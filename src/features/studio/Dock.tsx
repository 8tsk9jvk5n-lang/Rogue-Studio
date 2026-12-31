import type { ReactNode } from "react";
import { cx } from "../../components/ui";

/** One of the boxes under the preview: a title, what's in it, and its buttons at the bottom. */
export function Dock({ title, extra, children, tools, className }: { title: string; extra?: ReactNode; children: ReactNode; tools?: ReactNode; className?: string }) {
  return (
    <section aria-label={title} className={cx("flex min-h-0 min-w-0 flex-col rounded-lg border border-line bg-panel", className)}>
      <header className="flex h-9 shrink-0 items-center justify-between gap-2 border-b border-line pr-1.5 pl-3">
        <h2 className="truncate text-xs font-semibold">{title}</h2>
        {extra}
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-1.5">{children}</div>
      {tools && <div className="flex h-9 shrink-0 items-center gap-0.5 border-t border-line px-1.5">{tools}</div>}
    </section>
  );
}

export function IconButton({ label, onClick, children, disabled, strong }: { label: string; onClick: () => void; children: ReactNode; disabled?: boolean; strong?: boolean }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={onClick}
      className={cx("rounded p-1.5 disabled:cursor-not-allowed disabled:opacity-40", strong ? "bg-accent text-white hover:bg-accent-bright" : "text-muted hover:bg-panel-3 hover:text-fg")}
    >
      {children}
    </button>
  );
}
