# ADR-0008: Chatbot on YouTube, Kick and Facebook; not on TikTok

- Status: Accepted
- Date: 2026-12-19
- Extends: ADR-0007

## Context

The bot ran on Twitch only. The request was the same bot on every platform
Rogue Studio streams to: YouTube, Kick, Facebook and TikTok.

## Decision

The rules stay in `rogue-studio-core::bot` and are shared: one command list,
one set of timers, filters, loyalty points and giveaways for all chats.
Each platform gets a connector in `rogue-studio-chat` that turns its chat
into `ChatMessage`s and takes `Outbound` actions (say, delete, timeout).

| Platform | Reading chat | Replies and moderation | Sign-in |
|---|---|---|---|
| Twitch | IRC over TLS (ADR-0007) | IRC + Helix | Device code, user's public client |
| YouTube | Polls `liveChat/messages` of the channel's active broadcast, at YouTube's suggested interval and never faster than the user's minimum (default 5 s, for quota) | `liveChat/messages` insert/delete, `liveChat/bans` (temporary) | Google device flow, user's "TVs and Limited Input devices" client |
| Kick | Public Pusher feed used by kick.com's website (`chatrooms.{id}.v2`). Read-only without sign-in | Official API `api.kick.com/public/v1`: `/chat`, `DELETE /chat/{id}`, `/moderation/bans` | OAuth 2.1 authorization code + PKCE with a loopback redirect `http://localhost:39581/callback` |
| Facebook | Server-sent events from `streaming-graph.facebook.com/{live}/live_comments` for the Page's current live video | Comment reply; comment delete. No timeouts exist, so a timeout deletes the comment | Facebook Login for Devices, then the user picks a Page; the Page token is used |
| TikTok | **Not implemented** | — | — |

- Only one connection per platform runs at a time, but all four platforms can
  run together. A reply or moderation action goes back to the platform the
  message came from; timers, giveaway results and messages sent with "All
  chats" go to every connected chat.
- Every token, refresh token, client secret and Page token lives in the OS
  keychain (`{platform}/access-token`, `…/refresh-token`, `…/client-secret`,
  `facebook/page-token`). Refreshed tokens are written back as soon as a
  connector reports them.
- The bot's own messages echoed back by YouTube, Kick and Facebook are
  recognised and not processed again.
- Debug builds can point every connector at local stand-ins
  (`ROGUE_CHAT_TEST_ENDPOINT`, `ROGUE_KICK_TEST_PUSHER`); release builds
  cannot, so a token can never be sent to an address set from the environment.

### Why Kick reads an undocumented feed

Kick's official API delivers chat only by webhook to a public HTTPS server.
A desktop app has none, and relaying through a Rogue Studio server would
mean running infrastructure that sees every user's chat. The Pusher feed is
what kick.com's own web page uses; it needs no credentials. The risk is that
Kick changes it without notice; the UI says so. Everything that acts on the
channel uses the official, documented API.

### Why not TikTok

TikTok offers no API for reading or posting LIVE chat. Existing tools reverse
engineer TikTok's web client, need a third-party signing service, and need
the user's TikTok session cookie to post. That breaks TikTok's terms, risks
the user's account, and would mean handing credentials to an outside service.
Rogue Studio shows a card explaining this instead of a connection that could
stop working or get the account banned. If TikTok publishes a LIVE chat API,
it fits the same connector design.

## Consequences

- Users register a developer app per platform they want the bot on (each takes
  a few minutes; setup steps are in the app and in docs/PLATFORMS.md).
- YouTube costs API quota (about 5 units per poll on the default 10,000/day);
  a 5 s minimum covers a stream of several hours. When the quota runs out the
  connection stops with an explanation instead of retrying.
- Facebook apps in development mode work for the developer's own Pages;
  other people's Pages need Meta's App Review for the listed permissions.
- None of the connectors has been run against the real services yet (no
  internet access in the development environment); all are tested end to end
  against local stand-ins built from each platform's documentation.
