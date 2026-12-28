import { useApp } from "../../app/AppContext";
import { AVAILABLE_SECTIONS, SECTIONS } from "../../app/sections";
import { cx } from "../ui";

export function Sidebar() {
  const { section, navigate, state } = useApp();
  const isPro = state.settings?.uiMode === "professional";
  return (
    <nav aria-label="Main" className="flex w-56 shrink-0 flex-col border-r border-line bg-panel">
      <div className="flex h-14 items-center gap-2.5 border-b border-line px-4">
        <img src="/mark.png" alt="" className="size-8 object-contain" />
        <div className="leading-tight">
          <p className="text-sm font-semibold tracking-tight">Rogue Studio</p>
          <p className="text-[10px] text-faint">v{state.app?.version}</p>
        </div>
      </div>
      <ul className="flex-1 space-y-0.5 overflow-y-auto p-2">
        {SECTIONS.map((s) => {
          const Icon = s.icon;
          const active = s.id === section;
          const upcoming = !AVAILABLE_SECTIONS.includes(s.id);
          return (
            <li key={s.id}>
              <button
                type="button"
                onClick={() => navigate(s.id)}
                aria-current={active ? "page" : undefined}
                title={upcoming ? `${s.label}: arrives in Milestone ${s.milestone}` : undefined}
                className={cx(
                  "group flex h-9 w-full items-center gap-3 rounded-md px-2.5 text-sm transition-colors",
                  active ? "bg-accent-soft text-fg" : "text-muted hover:bg-panel-2 hover:text-fg",
                )}
              >
                <Icon className={cx("size-4 shrink-0", active ? "text-accent-bright" : "")} aria-hidden />
                <span className="flex-1 truncate text-left">{s.label}</span>
                {upcoming && (
                  <span className="rounded px-1 text-[10px] font-medium text-faint" aria-label={`Milestone ${s.milestone}`}>
                    {isPro ? `M${s.milestone}` : "Soon"}
                  </span>
                )}
              </button>
            </li>
          );
        })}
      </ul>
    </nav>
  );
}
