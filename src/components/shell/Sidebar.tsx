import { useApp } from "../../app/AppContext";
import { SECTIONS } from "../../app/sections";
import { cx } from "../ui";

const GROUPS = [...new Set(SECTIONS.map((s) => s.group))];

export function Sidebar() {
  const { section, navigate, state } = useApp();
  return (
    <nav aria-label="Main" className="flex w-56 shrink-0 flex-col border-r border-line bg-panel">
      <div className="flex h-14 shrink-0 items-center gap-2.5 border-b border-line px-4">
        <img src="/mark.png" alt="" className="size-8 object-contain" />
        <div className="leading-tight">
          <p className="text-sm font-semibold tracking-tight">Rogue Studio</p>
          <p className="text-[10px] text-faint">v{state.app?.version}</p>
        </div>
      </div>
      <div className="flex-1 space-y-3 overflow-y-auto p-2">
        {GROUPS.map((group) => (
          <section key={group} aria-label={group}>
            <h2 className="px-2.5 pt-1 pb-1 text-[11px] font-medium text-faint">{group}</h2>
            <ul className="space-y-0.5">
              {SECTIONS.filter((s) => s.group === group).map((s) => {
                const Icon = s.icon;
                const active = s.id === section;
                return (
                  <li key={s.id}>
                    <button
                      type="button"
                      onClick={() => navigate(s.id)}
                      aria-current={active ? "page" : undefined}
                      title={s.summary}
                      className={cx(
                        "flex h-9 w-full items-center gap-3 rounded-md px-2.5 text-sm transition-colors",
                        active ? "bg-accent-soft text-fg" : "text-muted hover:bg-panel-2 hover:text-fg",
                      )}
                    >
                      <Icon className={cx("size-4 shrink-0", active && "text-accent-bright")} aria-hidden />
                      <span className="flex-1 truncate text-left">{s.label}</span>
                    </button>
                  </li>
                );
              })}
            </ul>
          </section>
        ))}
      </div>
    </nav>
  );
}
