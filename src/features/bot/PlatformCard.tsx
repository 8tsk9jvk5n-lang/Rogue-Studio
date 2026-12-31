import { ChevronDown, Copy, ExternalLink, LogOut, Plug, Unplug } from "lucide-react";
import { useState, type FormEvent, type ReactNode } from "react";
import { useReadyApp } from "../../app/AppContext";
import { Badge, Button, cx, Field, Select, StatusDot, TextInput } from "../../components/ui";
import { toBackendError } from "../../lib/backend";
import type { BotOverview, ChatPlatform, ChatState, PlatformView, SignIn } from "../../lib/types";

interface Info {
  clientLabel: string;
  secretLabel?: string;
  channel?: string;
  readOnly: boolean;
  devUrl: string;
  steps: ReactNode[];
  note?: string;
}

export const PLATFORM_INFO: Record<ChatPlatform, Info> = {
  twitch: {
    clientLabel: "Client ID",
    channel: "Channel",
    readOnly: true,
    devUrl: "https://dev.twitch.tv/console/apps/create",
    steps: ["Register an application: category Chat Bot, client type Public, redirect URL http://localhost.", "Paste its client ID. No client secret is needed.", "Sign in with the account the bot should speak as."],
  },
  youtube: {
    clientLabel: "Client ID",
    secretLabel: "Client secret",
    readOnly: false,
    devUrl: "https://console.cloud.google.com/",
    steps: [
      "Create a project and enable the YouTube Data API v3.",
      "Set up the OAuth consent screen (External) and add your Google account as a test user.",
      "Create a client of type \"TVs and Limited Input devices\"; paste its client ID and secret.",
      "Sign in with the channel you stream on. The bot joins its live broadcast automatically.",
    ],
    note: "YouTube's API is checked every few seconds, and each check uses your Google project's daily quota. If the quota runs out the bot stops until it resets; Google can raise it on request.",
  },
  kick: {
    clientLabel: "Client ID",
    secretLabel: "Client secret",
    channel: "Channel",
    readOnly: true,
    devUrl: "https://kick.com/settings/developer",
    steps: [
      "Create an app with redirect URL http://localhost:39581/callback and the chat, moderation and “update channel” permissions.",
      "Paste its client ID and client secret.",
      "Sign in: your browser opens Kick and comes back to Rogue Studio.",
    ],
    note: "Kick's official API sends chat only to web servers, so the bot reads the public chat feed that kick.com's own website uses. It is not officially documented and could stop working if Kick changes it. Replies and moderation use Kick's official API.",
  },
  facebook: {
    clientLabel: "App ID",
    secretLabel: "Client token",
    readOnly: false,
    devUrl: "https://developers.facebook.com/apps/",
    steps: [
      "Create a Business app and add the Facebook Login product.",
      "In Facebook Login › Settings, turn on Login from Devices.",
      "Paste the app ID and the client token (Settings › Advanced).",
      "Sign in and choose the Page you go live on. Apps in development mode work for your own Pages.",
    ],
    note: "Facebook only shows who commented when the viewer allows it; others appear as \"Facebook user\". Facebook has no timeouts, so a timeout removes the comment instead.",
  },
};

export function stateView(s: ChatState): { tone: "success" | "warning" | "danger" | "neutral"; label: string } {
  switch (s.state) {
    case "joined":
      return { tone: s.readOnly ? "warning" : "success", label: s.readOnly ? "Connected, read-only" : "Connected" };
    case "connecting":
      return { tone: "neutral", label: "Connecting…" };
    case "reconnecting":
      return { tone: "warning", label: s.attempt === 0 ? "Waiting" : s.inSecs > 0 ? `Reconnecting in ${s.inSecs} s` : "Reconnecting…" };
    default:
      return s.error ? { tone: "danger", label: "Disconnected" } : { tone: "neutral", label: "Not connected" };
  }
}

export function PlatformCard({ view, chatState, signIn, setData, setSignIn }: { view: PlatformView; chatState: ChatState; signIn: SignIn; setData(d: BotOverview): void; setSignIn(s: SignIn): void }) {
  const { backend, isPro } = useReadyApp();
  const info = PLATFORM_INFO[view.id];
  const p = view.id;
  const [channel, setChannel] = useState(view.settings.channel);
  const [clientId, setClientId] = useState(view.settings.clientId);
  const [secret, setSecret] = useState("");
  const [chatroom, setChatroom] = useState(view.settings.extra.chatroomId ?? "");
  const [poll, setPoll] = useState(view.settings.extra.minPollSeconds ?? "5");
  const [page, setPage] = useState("");
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [setup, setSetup] = useState(false);
  const sv = stateView(chatState);
  const connected = chatState.state === "joined" || chatState.state === "connecting" || chatState.state === "reconnecting";
  const canConnect = view.signedIn || info.readOnly;

  async function run(name: string, fn: () => Promise<void>) {
    setBusy(name);
    setError(null);
    try {
      await fn();
    } catch (e) {
      setError(toBackendError(e).message);
    } finally {
      setBusy(null);
    }
  }

  async function signInNow(e: FormEvent) {
    e.preventDefault();
    await run("signin", async () => {
      if (clientId.trim() !== view.settings.clientId || secret.trim()) {
        setData(await backend.botSetCredentials(p, clientId, secret || null));
        setSecret("");
      }
      const s = await backend.botStartSignIn(p);
      setSignIn(s);
      if (s.state === "browser") await backend.openExternal(s.url);
    });
  }

  return (
    <section aria-label={`${view.name} chat`} className="rounded-lg border border-line bg-panel">
      <header className="flex items-center gap-2 border-b border-line px-4 py-3">
        <h2 className="flex-1 text-sm font-semibold">{view.name}</h2>
        <Badge tone={sv.tone}>
          <StatusDot tone={sv.tone} />
          {sv.label}
        </Badge>
      </header>
      <div className="space-y-3 p-4">
        {chatState.state === "stopped" && chatState.error && <p className="text-xs text-danger">{chatState.error}</p>}
        {chatState.state === "reconnecting" && <p className="text-xs text-warning">{chatState.reason}</p>}

        {info.channel && (
          <Field label={info.channel} htmlFor={`${p}-channel`}>
            <TextInput id={`${p}-channel`} value={channel} placeholder="your_channel" onChange={(e) => setChannel(e.target.value)} autoComplete="off" spellCheck={false} />
          </Field>
        )}
        {p === "facebook" && view.settings.extra.pageName && <p className="text-sm">Page: <strong>{view.settings.extra.pageName}</strong></p>}
        {p === "kick" && isPro && (
          <Field label="Chatroom number (optional)" htmlFor="kick-chatroom" hint="Found automatically when possible. If Kick blocks the lookup, open kick.com/api/v2/channels/your_name in your browser and copy the number after &quot;chatroom&quot;:{&quot;id&quot;:.">
            <TextInput id="kick-chatroom" value={chatroom} inputMode="numeric" onChange={(e) => setChatroom(e.target.value)} onBlur={() => chatroom !== (view.settings.extra.chatroomId ?? "") && void run("opt", async () => setData(await backend.botSetOption(p, "chatroomId", chatroom)))} />
          </Field>
        )}
        {p === "youtube" && isPro && (
          <Field label="Check chat every (seconds)" htmlFor="yt-poll" hint="Longer saves quota; YouTube may ask for longer.">
            <TextInput id="yt-poll" type="number" min={1} max={120} value={poll} onChange={(e) => setPoll(e.target.value)} onBlur={() => void run("opt", async () => setData(await backend.botSetOption(p, "minPollSeconds", poll)))} />
          </Field>
        )}
        <div className="flex flex-wrap gap-2">
          <Button
            size="sm"
            variant="primary"
            icon={<Plug className="size-3.5" />}
            busy={busy === "connect"}
            disabled={!canConnect}
            title={canConnect ? undefined : `Sign in with ${view.name} first.`}
            onClick={() =>
              void run("connect", async () => {
                // Save a typed chatroom number first, so the connection uses it.
                if (p === "kick" && chatroom.trim() !== (view.settings.extra.chatroomId ?? "")) {
                  if (channel.trim() !== view.settings.channel) await backend.botSetOption(p, "channel", channel);
                  await backend.botSetOption(p, "chatroomId", chatroom);
                }
                setData(await backend.botConnect(p, info.channel ? channel : undefined));
              })
            }
          >
            {connected ? "Reconnect" : "Connect"}
          </Button>
          {connected && (
            <Button size="sm" icon={<Unplug className="size-3.5" />} onClick={() => void run("disconnect", async () => setData(await backend.botDisconnect(p)))}>
              Disconnect
            </Button>
          )}
        </div>
        {!view.signedIn && info.readOnly && <p className="text-xs text-muted">Without sign-in the bot can read this chat but not reply or moderate.</p>}

        <div className="border-t border-line pt-3">
          {view.signedIn ? (
            <div className="flex items-center gap-2 text-sm">
              <span className="flex-1">
                Signed in as <strong>{view.settings.login}</strong>
              </span>
              <Button size="sm" variant="ghost" icon={<LogOut className="size-3.5" />} onClick={() => void run("signout", async () => setData(await backend.botSignOut(p)))}>
                Sign out
              </Button>
            </div>
          ) : signIn.state === "waiting" ? (
            <div className="space-y-2" aria-label={`${view.name} sign-in code`}>
              <p className="text-sm">Open the page below, sign in and enter:</p>
              <p className="rounded-md bg-panel-2 py-2 text-center font-mono text-xl font-semibold tracking-widest">{signIn.userCode}</p>
              <div className="flex flex-wrap gap-2">
                <Button size="sm" variant="primary" icon={<ExternalLink className="size-3.5" />} onClick={() => void run("open", () => backend.openExternal(signIn.verificationUri))}>
                  Open {signIn.verificationUri.replace(/^https:\/\/(www\.)?/, "").split("?")[0]}
                </Button>
                <Button size="sm" icon={<Copy className="size-3.5" />} onClick={() => void navigator.clipboard?.writeText(signIn.userCode)}>
                  Copy code
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void run("cancel", async () => { await backend.botCancelSignIn(p); setSignIn({ state: "idle" }); })}>
                  Cancel
                </Button>
              </div>
            </div>
          ) : signIn.state === "browser" ? (
            <div className="space-y-2">
              <p className="text-sm">Approve Rogue Studio in your browser; it comes back here by itself.</p>
              <div className="flex gap-2">
                <Button size="sm" icon={<ExternalLink className="size-3.5" />} onClick={() => void run("open", () => backend.openExternal(signIn.url))}>
                  Open again
                </Button>
                <Button size="sm" variant="ghost" onClick={() => void run("cancel", async () => { await backend.botCancelSignIn(p); setSignIn({ state: "idle" }); })}>
                  Cancel
                </Button>
              </div>
            </div>
          ) : signIn.state === "choosePage" ? (
            <form className="space-y-2" onSubmit={(e) => { e.preventDefault(); void run("page", async () => setData(await backend.facebookChoosePage(page || signIn.pages[0].id))); }}>
              <Field label="Page the bot speaks as" htmlFor="fb-page">
                <Select id="fb-page" value={page || signIn.pages[0].id} onChange={(e) => setPage(e.target.value)} options={signIn.pages.map((x) => ({ value: x.id, label: x.name }))} />
              </Field>
              <Button size="sm" type="submit" variant="primary">Use this Page</Button>
            </form>
          ) : (
            <div className="space-y-2">
              <button type="button" className="flex w-full items-center gap-1 text-left text-xs font-medium text-accent-bright" aria-expanded={setup} onClick={() => setSetup((v) => !v)}>
                <ChevronDown className={cx("size-3.5 transition-transform", setup ? "" : "-rotate-90")} aria-hidden /> Sign in so the bot can {info.readOnly ? "reply and moderate" : "join this chat"}
              </button>
              {setup && (
                <form className="space-y-3" onSubmit={signInNow}>
                  <ol className="list-decimal space-y-1 pl-4 text-xs text-muted">
                    <li>
                      Open{" "}
                      <button type="button" className="text-accent-bright underline" onClick={() => void run("open", () => backend.openExternal(info.devUrl))}>
                        {info.devUrl.replace(/^https:\/\/(www\.)?/, "").replace(/\/$/, "")}
                      </button>
                      .
                    </li>
                    {info.steps.map((s, i) => (
                      <li key={i}>{s}</li>
                    ))}
                  </ol>
                  <Field label={info.clientLabel} htmlFor={`${p}-client`}>
                    <TextInput id={`${p}-client`} value={clientId} onChange={(e) => setClientId(e.target.value)} autoComplete="off" spellCheck={false} />
                  </Field>
                  {info.secretLabel && (
                    <Field label={info.secretLabel} htmlFor={`${p}-secret`} hint="Kept in your system's secure credential store.">
                      <TextInput id={`${p}-secret`} type="password" value={secret} placeholder={view.hasSecret ? "Saved. Leave empty to keep it" : ""} onChange={(e) => setSecret(e.target.value)} autoComplete="off" />
                    </Field>
                  )}
                  {signIn.state === "failed" && <p className="text-xs text-danger">{signIn.error}</p>}
                  <Button size="sm" type="submit" variant="primary" busy={busy === "signin"} disabled={!clientId.trim()}>
                    Sign in with {view.name}
                  </Button>
                </form>
              )}
            </div>
          )}
        </div>
        {info.note && <p className="text-xs text-faint">{info.note}</p>}
        {error && <p className="text-xs text-danger" role="alert">{error}</p>}
      </div>
    </section>
  );
}

export function TikTokCard() {
  return (
    <section aria-label="TikTok chat" className="rounded-lg border border-line bg-panel">
      <header className="flex items-center gap-2 border-b border-line px-4 py-3">
        <h2 className="flex-1 text-sm font-semibold">TikTok LIVE</h2>
        <Badge>Not available</Badge>
      </header>
      <p className="p-4 text-xs text-muted">
        TikTok offers no API for apps to read or post LIVE chat. Tools that do it use unofficial connections that depend on third-party signing services and, to post, your login cookie. That breaks TikTok's terms and can put your account at risk, so Rogue Studio does not do it. If TikTok opens an official API, it will be added here.
      </p>
    </section>
  );
}
