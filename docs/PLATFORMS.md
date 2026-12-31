# Platform notes (Milestone 4)

| Platform | Server in Rogue Studio | Where the key is | Sign-in (OAuth) |
|---|---|---|---|
| Twitch | `rtmp://live.twitch.tv/app` (automatic ingest) | Creator Dashboard › Settings › Stream | Needs a Twitch developer application (client ID) |
| YouTube Live | `rtmps://a.rtmps.youtube.com:443/live2` (or RTMP) | YouTube Studio › Create › Go live | Needs a Google Cloud project with the YouTube Data API |
| Kick | User pastes the URL Kick shows | Creator Dashboard › Settings › Stream URL & Key | Needs a Kick developer application |
| Facebook Live | `rtmps://live-api-s.facebook.com:443/rtmp/` | Live Producer › Streaming software | Needs a Meta app with Live Video API access |
| TikTok LIVE | User pastes URL and key (only for accounts TikTok has given one; can change per session) | LIVE Center | No public streaming sign-in API |
| Custom | Any `rtmp://` or `rtmps://` URL | Your server | — |

Bitrate ceilings shown in the UI are advice only (Twitch: 6,000 kbps). Check
each platform's current guidance before relying on these URLs; they are
platform-controlled and can change.

## Chatbot

The bot can run in Twitch, YouTube, Kick and Facebook chat at the same time
(Bot & Commands › Chat & connection). Each platform needs a developer app of
your own, so no shared Rogue Studio credentials exist. Client secrets and all
tokens are kept in the OS keychain. Design: ADR-0007 and ADR-0008.

### Twitch

1. Register an application at https://dev.twitch.tv/console/apps/create:
   category **Chat Bot**, client type **Public**, redirect URL
   `http://localhost` (unused by the device flow, but required by the form).
2. Paste its client ID (no secret) and sign in with the account the bot
   should speak as. Without sign-in the bot can read but not reply.
3. To moderate a channel you don't own, make the bot a moderator there (`/mod botname`).
4. Overlay alerts and the viewer count use Twitch EventSub and the API.
   Follows need the bot to be the broadcaster or a moderator; subscriptions,
   gifts and cheers reach only the channel owner's sign-in. Sign-ins made
   before Milestone 6 lack the new permissions: sign in again for alerts.

### YouTube

1. In https://console.cloud.google.com create a project and enable the
   **YouTube Data API v3**.
2. Set up the OAuth consent screen (External) and add your Google account as a
   test user.
3. Create an OAuth client of type **TVs and Limited Input devices** and paste
   its client ID and secret.
4. Sign in with the channel you stream on. The bot finds the active broadcast
   when you connect; connect after you have gone live.
5. Each chat check uses quota from your project (10,000 units a day by
   default). "Check chat every" (default 5 s) trades reply speed for quota.

### Kick

1. At https://kick.com/settings/developer create an app with redirect URL
   `http://localhost:39581/callback` and the permissions for reading your
   user and channel, updating your channel (`channel:write`, for the title
   and category), writing chat, banning, and managing chat messages.
2. Paste its client ID and client secret, then sign in: your browser opens
   Kick and returns to Rogue Studio.
3. Enter your channel name. The chatroom number is found automatically; if
   Kick blocks the lookup, open `kick.com/api/v2/channels/<name>` in your
   browser and copy the number after `"chatroom":{"id":`.
4. Without sign-in the bot reads chat only. Reading uses the public feed of
   kick.com's website (not officially documented); replies and moderation
   use Kick's official API.

### Facebook (Pages)

1. At https://developers.facebook.com/apps create a **Business** app and add
   **Facebook Login**. In its settings, turn on **Login from Devices**.
2. Paste the app ID and the client token (App settings › Advanced).
3. Sign in, approve the Page permissions, and choose the Page you go live on.
4. Connect while the Page is live. Comments from viewers who haven't allowed
   apps to see their name appear as "Facebook user". Facebook has no
   timeouts; a timeout removes the comment instead.
5. In development mode the app works for Pages you manage. Pages of other
   people need Meta's App Review for `pages_read_engagement`,
   `pages_read_user_content` and `pages_manage_engagement`.

### Title and category

**Title & category** in Studio changes them on every platform the bot is
signed in to with the channel's own account.

- Twitch: title and category. Sign-ins from before 0.2.2 have to sign in again
  (`channel:manage:broadcast`).
- YouTube: the title of the stream that's live, or else of the next planned
  one. The description, tags and category stay. Costs about 52 quota units.
- Kick: title and category. The app needs `channel:write`; sign in again after
  switching it on.
- Facebook: change it in Live Producer.

### TikTok LIVE

Not supported. TikTok has no API for LIVE chat; the tools that read it rely
on unofficial signing services and your login cookie, which breaks TikTok's
terms and puts the account at risk. See ADR-0008.
