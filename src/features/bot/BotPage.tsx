import { useEffect, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { cx, Notice, PageHeader, Spinner } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { BotOverview } from "../../lib/types";
import { ChatTab } from "./ChatTab";
import { CommandsTab } from "./CommandsTab";
import { GiveawaysTab } from "./GiveawaysTab";
import { LoyaltyTab } from "./LoyaltyTab";
import { ModerationTab } from "./ModerationTab";
import { TimersTab } from "./TimersTab";

const TABS = [
  { id: "chat", label: "Chat & connection" },
  { id: "commands", label: "Commands" },
  { id: "timers", label: "Timers" },
  { id: "moderation", label: "Moderation" },
  { id: "loyalty", label: "Loyalty" },
  { id: "giveaways", label: "Giveaways" },
] as const;
type TabId = (typeof TABS)[number]["id"];

export function BotPage() {
  const { backend } = useReadyApp();
  const [data, setData] = useState<BotOverview | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tab, setTab] = useState<TabId>("chat");

  useEffect(() => {
    backend.getBot().then(setData).catch((e) => setError(toBackendError(e).message));
  }, [backend]);

  if (error) return <Notice tone="danger" title="The bot could not load">{error}</Notice>;
  if (!data) return <Spinner label="Loading the bot…" />;

  return (
    <div>
      <PageHeader title="Bot & Commands" description="Rogue Studio's built-in chatbot for Twitch, YouTube, Kick and Facebook, in all of them at once: commands, timed messages, moderation, loyalty points and giveaways." />
      <div role="tablist" aria-label="Bot sections" className="mb-4 flex gap-1 border-b border-line">
        {TABS.map((t) => (
          <button
            key={t.id}
            type="button"
            role="tab"
            aria-selected={tab === t.id}
            onClick={() => setTab(t.id)}
            className={cx("-mb-px border-b-2 px-3 py-2 text-sm transition-colors", tab === t.id ? "border-accent text-fg" : "border-transparent text-muted hover:text-fg")}
          >
            {t.label}
          </button>
        ))}
      </div>
      {tab === "chat" && <ChatTab data={data} setData={setData} />}
      {tab === "commands" && <CommandsTab data={data} setData={setData} />}
      {tab === "timers" && <TimersTab data={data} setData={setData} />}
      {tab === "moderation" && <ModerationTab data={data} setData={setData} />}
      {tab === "loyalty" && <LoyaltyTab data={data} setData={setData} />}
      {tab === "giveaways" && <GiveawaysTab data={data} setData={setData} />}
    </div>
  );
}
