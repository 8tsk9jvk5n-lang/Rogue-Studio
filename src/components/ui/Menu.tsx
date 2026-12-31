import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { cx } from ".";

export type MenuItem = { label: string; icon?: ReactNode; onClick: () => void; /** The keys that do the same. */ hint?: string; disabled?: boolean; danger?: boolean } | "line";
export interface MenuAt {
  x: number;
  y: number;
  label: string;
  items: MenuItem[];
}

/** The menu of the right mouse button. Closes on a choice, a click beside it and Escape. */
export function Menu({ at, onClose }: { at: MenuAt | null; onClose: () => void }) {
  const ref = useRef<HTMLDivElement>(null);
  const [place, setPlace] = useState({ left: 0, top: 0 });

  // Kept inside the window.
  useLayoutEffect(() => {
    if (!at || !ref.current) return;
    const { offsetWidth: w, offsetHeight: h } = ref.current;
    setPlace({ left: Math.max(4, Math.min(at.x, window.innerWidth - w - 4)), top: Math.max(4, Math.min(at.y, window.innerHeight - h - 4)) });
    ref.current.querySelector<HTMLElement>("button:not(:disabled)")?.focus({ preventScroll: true });
  }, [at]);

  useEffect(() => {
    if (!at) return;
    const press = (e: Event) => !ref.current?.contains(e.target as Node) && onClose();
    window.addEventListener("pointerdown", press, true);
    window.addEventListener("resize", onClose);
    window.addEventListener("blur", onClose);
    return () => {
      window.removeEventListener("pointerdown", press, true);
      window.removeEventListener("resize", onClose);
      window.removeEventListener("blur", onClose);
    };
  }, [at, onClose]);

  if (!at) return null;

  function key(e: KeyboardEvent) {
    if (e.key === "Escape" || e.key === "Tab") return onClose();
    if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
    e.preventDefault();
    const all = [...ref.current!.querySelectorAll<HTMLElement>("button:not(:disabled)")];
    const i = all.indexOf(document.activeElement as HTMLElement);
    all[(i + (e.key === "ArrowDown" ? 1 : -1) + all.length) % all.length]?.focus();
  }

  return (
    <div ref={ref} role="menu" aria-label={at.label} onKeyDown={key} onContextMenu={(e) => e.preventDefault()} style={place} className="fixed z-50 min-w-52 rounded-md border border-line-strong bg-panel-2 p-1 text-sm shadow-2xl">
      {at.items.map((item, i) =>
        item === "line" ? (
          <hr key={i} className="my-1 border-line" />
        ) : (
          <button
            key={item.label}
            type="button"
            role="menuitem"
            disabled={item.disabled}
            onClick={() => {
              onClose();
              item.onClick();
            }}
            className={cx("flex h-8 w-full items-center gap-2.5 rounded px-2.5 text-left hover:bg-accent-soft focus-visible:bg-accent-soft focus-visible:outline-none disabled:opacity-40 disabled:hover:bg-transparent", item.danger && "text-danger")}
          >
            <span className="flex size-4 items-center justify-center text-muted">{item.icon}</span>
            <span className="flex-1">{item.label}</span>
            {item.hint && <span aria-hidden className="pl-4 text-xs text-faint">{item.hint}</span>}
          </button>
        ),
      )}
    </div>
  );
}
