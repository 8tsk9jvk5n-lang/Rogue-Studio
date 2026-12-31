import { Send } from "lucide-react";
import { useEffect, useRef, useState, type FormEvent } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, Card, cx, Notice, Select, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { ChatLogEntry, ChatPlatform, ChatState, Role, SignIn } from "../../lib/types";
import { PlatformCard, TikTokCard } from "./PlatformCard";
import { ROLES, type TabProps } from "./shared";
import { keepSame, whileVisible } from "../../lib/visible";

const KIND_STYLE: Record<ChatLogEntry["kind"], string> = {
  chat: "text-fg",
  test: "text-fg",
  bot: "text-accent-bright",
  mod: "text-warning",
  notice: "text-muted italic",
  error: "text-danger",
};

const SHORT: Record<ChatPlatform, string> = { twitch: "Twitch", youtube: "YouTube", kick: "Kick", facebook: "Facebook" };

export function ChatTab({ data, setData }: TabProps) {
  const { backend } = useReadyApp();
  const [log, setLog] = useState<ChatLogEntry[]>([]);
  const [states, setStates] = useState<Record<string, ChatState>>(() => Object.fromEntries(data.platforms.map((p) => [p.id, p.chatState])));
  const [signIns, setSignIns] = useState<Record<string, SignIn>>(() => Object.fromEntries(data.platforms.map((p) => [p.id, p.signIn])));
  const [error, setError] = useState<string | null>(null);
  const [say, setSay] = useState("");
  const [sayTo, setSayTo] = useState<"" | ChatPlatform>("");
  const [test, setTest] = useState("");
  const [testRole, setTestRole] = useState<Role>("everyone");
  const after = useRef(0);
  const bottom = useRef<HTMLDivElement>(null);
  const signInsRef = useRef(signIns);
  signInsRef.current = signIns;

  // Live log: poll once a second while this tab is open.
  useEffect(() => {
    let alive = true;
    const pull = () =>
      backend
        .getChatLog(after.current)
        .then((l) => {
          if (!alive) return;
          if (l.entries.length) {
            after.current = l.entries[l.entries.length - 1].seq;
            setLog((old) => [...old, ...l.entries].slice(-300));
          }
          setStates((old) => keepSame(old, l.states));
          const before = signInsRef.current;
          const finished = Object.entries(l.signIn).some(([id, s]) => before[id]?.state !== s.state && (s.state === "done" || s.state === "choosePage"));
          setSignIns((old) => keepSame(old, l.signIn));
          if (finished) backend.getBot().then(setData).catch(() => {});
        })
        .catch(() => {});
    void pull();
    const stop = whileVisible(pull, 1000);
    return () => {
      alive = false;
      stop();
    };
  }, [backend, setData]);

  useEffect(() => bottom.current?.scrollIntoView?.({ block: "nearest" }), [log.length]);

  async function run(fn: () => Promise<void>) {
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(toBackendError(e).message);
    }
  }

  const sendable = data.platforms.filter((p) => {
    const s = states[p.id];
    return s?.state === "joined" && !s.readOnly;
  });

  return (
    <div className="grid gap-4 xl:grid-cols-[24rem_1fr]">
      <div className="space-y-3">
        {data.platforms.map((p) => (
          <PlatformCard
            key={p.id}
            view={p}
            chatState={states[p.id] ?? p.chatState}
            signIn={signIns[p.id] ?? p.signIn}
            setData={setData}
            setSignIn={(s) => setSignIns((old) => ({ ...old, [p.id]: s }))}
          />
        ))}
        <TikTokCard />
      </div>

      <Card title="Chat" description="Every connected chat in one place: messages, bot replies and moderation as they happen.">
        <div role="log" aria-label="Chat activity" className="h-[30rem] space-y-1 overflow-y-auto rounded-md bg-bg p-3 text-sm">
          {log.length === 0 && <p className="text-xs text-faint">Nothing yet. Connect a chat, or try a command below.</p>}
          {log.map((e) => (
            <p key={e.seq} className={cx("break-words", KIND_STYLE[e.kind])}>
              <span className="mr-2 font-mono text-[11px] text-faint">{new Date(e.at).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" })}</span>
              {e.platform && <Badge className="mr-1 not-italic">{SHORT[e.platform]}</Badge>}
              {e.kind === "bot" && <span className="mr-1 font-semibold">Bot:</span>}
              {e.kind === "mod" && <span className="mr-1 font-semibold">Mod:</span>}
              {e.kind === "test" && <Badge className="mr-1">test</Badge>}
              {e.user && <span className="mr-1 font-semibold">{e.user}{e.kind === "mod" ? "" : ":"}</span>}
              {e.text}
            </p>
          ))}
          <div ref={bottom} />
        </div>
        {error && <Notice tone="danger" title="Something went wrong" className="mt-3">{error}</Notice>}
        <form
          className="mt-3 flex gap-2"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            void run(async () => {
              await backend.botSay(say, sayTo || undefined);
              setSay("");
            });
          }}
        >
          <Select aria-label="Send to" className="w-36" value={sayTo} onChange={(e) => setSayTo(e.target.value as "" | ChatPlatform)} options={[{ value: "", label: "All chats" }, ...sendable.map((p) => ({ value: p.id, label: p.name }))]} />
          <TextInput aria-label="Message to send as the bot" value={say} maxLength={500} disabled={!sendable.length} placeholder={sendable.length ? "Send a message as the bot" : "Sign in and connect to send messages"} onChange={(e) => setSay(e.target.value)} />
          <Button type="submit" icon={<Send className="size-4" />} disabled={!sendable.length || !say.trim()}>
            Send
          </Button>
        </form>
        <form
          className="mt-2 flex gap-2"
          onSubmit={(e: FormEvent) => {
            e.preventDefault();
            void run(async () => {
              await backend.botTestMessage(test, testRole);
              setTest("");
            });
          }}
        >
          <Select aria-label="Test as" className="w-36" value={testRole} onChange={(e) => setTestRole(e.target.value as Role)} options={ROLES.filter((r) => r.value !== "broadcaster")} />
          <TextInput aria-label="Test message" value={test} placeholder="Try the bot without going online, e.g. !discord" onChange={(e) => setTest(e.target.value)} />
          <Button type="submit" disabled={!test.trim()}>
            Try
          </Button>
        </form>
        <p className="mt-1 text-xs text-faint">Try runs your commands and moderation. Plugins and automations only react to real chat, and nothing is sent to any platform.</p>
      </Card>
    </div>
  );
}
