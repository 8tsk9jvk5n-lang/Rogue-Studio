// The chat of every connected platform: following it, and showing its lines.
import { useEffect, useRef, useState } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, cx } from "../../components/ui";
import type { ChatLog, ChatLogEntry, ChatPlatform } from "../../lib/types";
import { whileVisible } from "../../lib/visible";

const KIND_STYLE: Record<ChatLogEntry["kind"], string> = {
  chat: "text-fg",
  test: "text-fg",
  bot: "text-accent-bright",
  event: "text-success",
  mod: "text-warning",
  notice: "text-muted italic",
  error: "text-danger",
};
const SHORT: Record<ChatPlatform, string> = { twitch: "Twitch", youtube: "YouTube", kick: "Kick", facebook: "Facebook" };

/** Looks once a second while it's on screen. `onLook` gets the connections too. */
export function useChatLog(onLook?: (l: ChatLog) => void) {
  const { backend } = useReadyApp();
  const [log, setLog] = useState<ChatLogEntry[]>([]);
  const after = useRef(0);
  const look = useRef(onLook);
  look.current = onLook;
  useEffect(() => {
    let alive = true;
    const pull = () =>
      backend
        .getChatLog(after.current)
        .then((l) => {
          if (!alive) return;
          // Two looks at once can bring the same line; each shows once.
          const fresh = l.entries.filter((e) => e.seq > after.current);
          if (fresh.length) {
            after.current = fresh[fresh.length - 1].seq;
            setLog((old) => [...old, ...fresh].slice(-300));
          }
          look.current?.(l);
        })
        .catch(() => {});
    void pull();
    const stop = whileVisible(pull, 1000);
    return () => {
      alive = false;
      stop();
    };
  }, [backend]);
  return log;
}

/** The lines, with the newest in view; scrolled up to read back, it stays there. */
export function ChatLines({ log, label, empty, times = true, className }: { log: ChatLogEntry[]; label: string; empty: string; times?: boolean; className?: string }) {
  const box = useRef<HTMLDivElement>(null);
  const atEnd = useRef(true);
  const last = log[log.length - 1]?.seq;
  useEffect(() => {
    if (box.current && atEnd.current) box.current.scrollTop = box.current.scrollHeight;
  }, [last]);
  return (
    <div
      ref={box}
      role="log"
      aria-label={label}
      tabIndex={0}
      onScroll={(e) => {
        const b = e.currentTarget;
        atEnd.current = b.scrollHeight - b.scrollTop - b.clientHeight < 40;
      }}
      className={cx("space-y-1 overflow-y-auto text-sm", className)}
    >
      {log.length === 0 && <p className="text-xs text-faint">{empty}</p>}
      {log.map((e) => (
        <p key={e.seq} className={cx("break-words", KIND_STYLE[e.kind])}>
          {times && <span className="mr-2 font-mono text-[11px] text-faint">{new Date(e.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</span>}
          {e.platform && <Badge className="mr-1 not-italic">{SHORT[e.platform]}</Badge>}
          {e.kind === "bot" && <span className="mr-1 font-semibold">Bot:</span>}
          {e.kind === "mod" && <span className="mr-1 font-semibold">Mod:</span>}
          {e.kind === "test" && <Badge className="mr-1">test</Badge>}
          {e.user && e.kind !== "event" && <span className="mr-1 font-semibold">{e.user}{e.kind === "mod" ? "" : ":"}</span>}
          {e.text}
        </p>
      ))}
    </div>
  );
}
