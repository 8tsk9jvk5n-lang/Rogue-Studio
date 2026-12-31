import { Send } from "lucide-react";
import { useState, type FormEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Button, cx, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { ChatLog } from "../../lib/types";
import { ChatLines, useChatLog } from "../bot/chatLog";

/** Chat of every connected platform, next to the preview. */
export function ChatPanel({ className }: { className?: string }) {
  const { backend, navigate } = useReadyApp();
  const [states, setStates] = useState<ChatLog["states"] | null>(null);
  const [say, setSay] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const log = useChatLog((l) => setStates((old) => (JSON.stringify(old) === JSON.stringify(l.states) ? old : l.states)));
  const all = Object.values(states ?? {});
  const connected = all.some((s) => s.state !== "stopped");
  const canSend = all.some((s) => s.state === "joined" && !s.readOnly);

  async function send(e: FormEvent) {
    e.preventDefault();
    if (!say.trim() || busy) return;
    setBusy(true);
    setError(null);
    try {
      await backend.botSay(say);
      setSay("");
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <section aria-label="Chat" className={cx("flex min-h-0 flex-col rounded-lg border border-line bg-panel", className)}>
      <h2 className="shrink-0 border-b border-line px-3 py-2 text-xs font-semibold">Chat</h2>
      {states && !connected && !log.some((e) => e.kind === "chat") ? (
        <div className="space-y-3 p-3">
          <p className="text-sm text-muted">No chat is connected yet. Connect Twitch, YouTube, Kick or Facebook once, and it shows here.</p>
          <Button size="sm" onClick={() => navigate("bot")}>Connect a chat</Button>
        </div>
      ) : (
        <>
          <ChatLines log={log} label="Chat messages" times={false} empty="Quiet so far." className="min-h-0 flex-1 p-3" />
          {error && <p role="alert" className="px-3 pb-2 text-xs text-danger">{error}</p>}
          {canSend ? (
            <form onSubmit={send} className="flex shrink-0 gap-1.5 border-t border-line p-1.5">
              <TextInput aria-label="Message to every chat" className="h-8 min-w-0 flex-1 text-sm" value={say} maxLength={500} placeholder="Send a message" onChange={(e) => setSay(e.target.value)} />
              <Button size="sm" type="submit" aria-label="Send" disabled={!say.trim() || busy} icon={<Send className="size-3.5" />} />
            </form>
          ) : (
            connected && <p className="shrink-0 border-t border-line px-3 py-2 text-xs text-muted">Sign in under Bot & Commands to send messages.</p>
          )}
        </>
      )}
    </section>
  );
}
