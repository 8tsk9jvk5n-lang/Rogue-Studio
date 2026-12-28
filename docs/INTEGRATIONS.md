# Integrations

Open **Integrations** in the sidebar, pick a service, enter its key or sign
in, and switch it on. Rogue Studio reconnects by itself and starts the ones
that are on with the app. Keys and sign-ins are kept in your system's
keychain.

| Service | What it adds | What you need |
|---|---|---|
| **Elgato Stream Deck** | Keys that control Rogue Studio and show its state | Stream Deck app 7.1 or later |
| **Pulsoid** | Heart rate | Your access token, or a client ID and the sign-in button |
| **HypeRate** | Heart rate | The ID in the HypeRate app and an API key (hyperate.io/api) |
| **Streamlabs** | Tips, Streamlabs Charity donations | Your Socket API token |
| **StreamElements** | Tips | Your JWT token |
| **Tiltify** | Donations, campaign total | The campaign's address, and a client ID and secret from your Tiltify dashboard |
| **Extra Life / DonorDrive** | Donations, page total | Your fundraising page |
| **Crowd Control** | Effects viewers send | An Application ID (a free "Signals" app) and the sign-in button |
| **Streamer.bot** | Run its actions; react to actions and custom events | Its WebSocket server started |
| **VTube Studio** | Hotkeys, expressions, models | Its plugin API turned on; press Allow once |
| **Discord** | Posts to a channel | A channel webhook |

Release builds can include the Pulsoid, HypeRate and Crowd Control keys, and
then the fields for them don't appear ([RELEASING.md](RELEASING.md)).

## Stream Deck

1. Integrations › Elgato Stream Deck › **Install the Stream Deck plugin**.
2. Drag keys from the "Rogue Studio" group onto your deck.
3. Rogue Studio asks whether the Stream Deck may connect. The keys show the
   same four digits; press **Allow** if they match.

| Key | Press | Hold | Shows |
|---|---|---|---|
| Go Live | Goes live | Ends the stream (a short press doesn't, unless you choose so) | Time live |
| Record | Starts or stops | | Recording time |
| Switch Scene | Switches | | Lit while the scene is on |
| Run Workflow | Runs it, like "Run now" | | A tick or a warning |
| Mute | Mutes or unmutes in every scene that has the source | | Red and crossed out while muted |
| Variable | Adds or sets a value | Sets another value, e.g. 0 | The value |
| Save Replay | Saves the replay buffer | | A tick or a warning |
| Heart Rate | | | The rate |

![Key faces](screenshots/stream-deck-keys.png)

A warning triangle means Rogue Studio refused, for example Go Live without a
destination switched on. "Remove" under Allowed devices cuts a Stream Deck off
at once.

## Where the values go

- **Overlays:** the Heart rate widget; tips, donations and effects in Alerts
  and Recent events; `{heartRate}`, `{charityRaised}` and `{charityGoal}` in
  text widgets. A heart rate disappears 15 seconds after the last reading.
- **Automation:** the triggers "Heart rate", "Streamer.bot" and "Follow, sub,
  tip…", and the steps in [AUTOMATION.md](AUTOMATION.md).
- **Bot commands:** `{heartRate}` in a response.
- **Plugins:** the "alert" event includes tips, donations and effects.

### Fields for `{payload.…}`

| Event | Fields |
|---|---|
| Tip, donation | `amount` (number), `currency`, `formatted` |
| Crowd Control effect | `effect`, `effectId`, `quantity`, `duration`, `game`, `test` |
| Streamer.bot action | What Streamer.bot sends, e.g. `arguments.NAME` |
| Streamer.bot custom event | Your own JSON |

### Streamer.bot custom events

In a C# sub-action:

```csharp
CPH.WebsocketBroadcastJson("{\"event\":\"boss\",\"hp\":40}");
```

Trigger: Streamer.bot › Sends a custom event › `boss`; use `{payload.hp}`.

## Good to know

- Follows and subs come from your platforms, so they are not taken from
  Streamlabs or StreamElements a second time.
- With StreamElements tip moderation, a tip shows once it is allowed.
- Tiltify is checked every 10 seconds. DonorDrive asks for at most one request
  every 15 seconds, so donations there appear within about half a minute.
- Donations made before connecting count in the total but aren't announced.
- A Crowd Control sign-in lasts a day and renews while Rogue Studio is open.
  After a longer break you may have to sign in again.
- Tiltify team campaigns aren't supported.
- Services that only push events to public web servers, such as Ko-fi, can't
  reach an app on your computer. If another tool on your computer receives them, it can pass them on through a
  Streamer.bot action or a signed webhook.

## Privacy

Rogue Studio talks to each service directly, and only while it is on. Viewer
names and messages from it are treated like chat. A donor's e-mail address,
which StreamElements includes, is dropped on arrival.
