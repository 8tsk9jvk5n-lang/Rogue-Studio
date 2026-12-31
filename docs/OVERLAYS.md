# Overlays

Overlays are canvases of widgets drawn over your stream: chat, alerts, goals,
countdowns and more. Make them on the **Overlays** page, then use them in two
ways:

- **In Rogue Studio:** Studio › Layers › Add › Overlay. The overlay fits the
  canvas; move or resize it in the preview like any layer.
- **In OBS, Meld, vMix or any app with a browser source:** copy the address
  under the editor and add a Browser source with it, at the overlay's size
  (shown next to the address). It works on this computer while Rogue Studio
  is open.

## Editor

- **Add widget**, then drag to move and drag the handles to resize. Edges and
  centres snap to the canvas and to other widgets; hold **Alt** to place
  freely.
- Arrow keys nudge by 1 px (**Shift**: 10 px), **Delete** removes,
  **Ctrl+D** duplicates, **Ctrl+Z** / **Ctrl+Shift+Z** undo and redo.
- **Layers** sets the order (top of the list is drawn on top), and hides or
  locks widgets.
- Changes save automatically. If one can't be saved, the editor says why and
  keeps what you typed.
- **Test alert** plays a sample alert on this overlay, labelled as a test
  viewer. **Clear alerts** skips what's playing and queued.

## Widgets

| Widget | Shows | Where the data comes from |
|---|---|---|
| Chat box | Messages from every connected chat, newest at the bottom; optional hide-after and command filter | Bot & Commands connections |
| Alerts | One event at a time, with your text per kind and an optional image | Twitch EventSub, YouTube chat events, the bot (see below) |
| Recent events | The latest events | Same as alerts |
| Goal | Title, progress and a bar | You (buttons in the editor) |
| Countdown | Time left to a moment, then your "done" text | Your computer's clock |
| Viewer count | Viewers on one platform or all added up | Each platform's API, checked once a minute |
| Heart rate | A beating heart and your rate; another colour from a rate you choose | Pulsoid or HypeRate ([INTEGRATIONS.md](INTEGRATIONS.md)) |
| Leaderboard | Top loyalty points | Bot & Commands › Loyalty |
| Now playing | The first line of a text file | A file your music app or a tool like Tuna or Snip updates |
| Text, Image, Shape | Static content; text can show automation variables with `{var.NAME}` (e.g. `Deaths: {var.deaths}`), `{heartRate}`, `{charityRaised}` and `{charityGoal}` ("–" when there is none) | You, automation, integrations |
| Custom code | Your HTML, CSS and JavaScript | Events through the widget API |

Widgets with nothing real to show draw nothing: no viewer count before a
platform reports one, no song while the file is empty, no leaderboard before
anyone has points.

### Alert events by platform

| Event | Twitch | YouTube | Kick | Facebook |
|---|---|---|---|---|
| Follow | ✓ (bot must be broadcaster or moderator) | — | — | — |
| Subscription, resub | ✓ (channel owner's sign-in) | Membership, milestone | — | — |
| Gifted subs | ✓ (channel owner's sign-in) | Gifted memberships | — | — |
| Cheers / Super Chat | Cheers (channel owner's sign-in) | Super Chat, Super Sticker | — | — |
| Raid | ✓ | — | — | — |
| Giveaway winner | from the bot, any platform | | | |
| First message | from the bot, any platform (off by default) | | | |

Tips (Streamlabs, StreamElements), charity donations (Tiltify, Extra Life) and
Crowd Control effects come from [integrations](INTEGRATIONS.md), whatever
platform you stream on. Alerts widgets made before Milestone 10 need these
kinds ticked.

Kick's official API delivers events only to web servers, and Facebook offers
none of these to apps, so those cells stay empty rather than relying on
unofficial feeds. Twitch alerts need permissions added in this version: if
the bot was signed in before, the chat log says which alerts need you to sign
in again.

## Custom code widgets

Custom code runs in browser sources and the editor preview, inside a sandbox
with no network access (no fetch, no external images, scripts or fonts;
`data:` URLs work). Rogue Studio's own scenes can't run web code, so the
widget doesn't appear there.

```js
// type: "chat" | "chatDeleted" | "activity" | "viewers" | "heartRate" | "*" (everything)
Rogue.on("chat", (m) => { /* m.id, m.platform, m.user, m.text */ });
Rogue.on("chatDeleted", (m) => { /* m.id: removed by moderation */ });
Rogue.on("activity", (a) => {
  // a.kind: follow, subscribe, giftSubs, cheer, raid, superChat,
  //         membership, giveawayWinner, firstChat, tip, charityDonation,
  //         crowdControl
  // a.platform, a.user, a.amount ("100 bits", "€5.00", "42 viewers"…),
  // a.message, a.text (ready-made sentence), a.test (true for test alerts)
});
Rogue.on("viewers", (v) => { /* v.total, v.platforms.twitch … */ });
Rogue.on("heartRate", (h) => { /* h.bpm, or null when readings stop */ });
// Rogue.width, Rogue.height: the widget's size in pixels.
```

## Plugin widgets

Plugins can include widgets; they're listed at the top of **Add widget** and
added as custom code widgets. Their data comes from the plugin through
`Rogue.onPlugin(fn)` (see [PLUGINS.md](PLUGINS.md)).

## Fonts

Built-in widgets use Inter (bundled, SIL Open Font License; see
`crates/rogue-studio-overlay/fonts/OFL.txt`) or any font installed on your
computer. Emoji and other scripts fall back to installed fonts.

## Privacy and security

- The overlay server listens on 127.0.0.1 only and needs the key in the
  address; requests from other names (DNS rebinding) are refused.
- The key is kept in the OS keychain, but apps you paste the address into
  store it too, and so does the webview's cache. It only guards overlay data
  on this computer.
- Browser-source pages show chat messages and names from your chats, as an
  overlay must.
