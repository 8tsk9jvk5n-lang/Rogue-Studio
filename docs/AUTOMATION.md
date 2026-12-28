# Automation

Automation runs **workflows**: when something happens (the trigger), and the
conditions hold, Rogue Studio does a list of steps. Open **Automation** in the
sidebar and press **New workflow**. You can start from a template:

| Template | What it does |
|---|---|
| Thank raiders | When someone raids: thanks them in chat and gives a shout-out |
| Be right back | Ctrl+Shift+B (⌘⇧B on Mac) switches to a scene you choose |
| Death counter | Moderators type `!death` to add one; anyone types `!deaths` to see the count |
| Record every stream | Starts recording when you go live |
| Voice death counter | Say "rogue, death counter add one" (any number); "…reset" starts over |
| Voice: be right back | Say "rogue, be right back" to switch to a scene you choose |
| Heart rate too high | Tells chat when your heart rate reaches 140 |
| Thank tippers | Thanks people who tip through Streamlabs or StreamElements |
| Announce on Discord | Posts to your Discord channel when you go live |

Workflows run while Rogue Studio is open. Every run, every step and every
skipped trigger (with the reason) appears under **Recent runs**.

![Automation page](screenshots/automation.png)

## Triggers

| Trigger | Fires when |
|---|---|
| Chat command | Someone types the command (`!brb`) in any connected chat. Set who may use it: everyone, subscribers, VIPs, moderators or you |
| Chat message contains… | A chat message contains the text (case doesn't matter) |
| Follow, sub, tip, raid, effect… | An alert event arrives, also tips, charity donations and Crowd Control effects ([INTEGRATIONS.md](INTEGRATIONS.md)). Optional minimum amount, compared with the first number in the event (bits, raid viewers, months, money), and optional text it must contain (such as an effect's name) |
| Heart rate | Your rate reaches a limit, or drops to one. It fires once; the rate must move back by 5 before it fires again |
| Streamer.bot | Streamer.bot runs an action, or broadcasts a custom event |
| Stream started / ended | You go live / you end the stream (from the app or a workflow) |
| Recording started / stopped | |
| Scene changed | The live scene changes (to any scene, or a chosen one) |
| Hotkey | A keyboard shortcut, also while a game has focus |
| Webhook | A signed request from a tool on this computer (see below) |
| Every few minutes | On a timer, optionally only while live |
| Plugin event | An installed plugin reports something (e.g. a poll ended); its data is `{payload.NAME}` |
| Voice command | You say one of its phrases (offline; see [VOICE.md](VOICE.md)). `{number}` in a phrase catches a spoken number |

Test messages sent from the Bot page don't trigger workflows.

## Conditions ("Only if")

Live or not · current scene is / isn't · a variable compared with a value ·
time of day (a range may cross midnight) · the event came from a platform ·
your heart rate compared with a number (never true without a reading).
All conditions must hold.

## Steps ("Do")

Switch scene · show / hide / toggle a source · mute / unmute a source ·
show or hide an overlay widget · set or add to a goal · send a chat message
(to the chat it came from, or one platform) · wait · start / stop recording ·
save replay · go live · end stream · set or add to a variable · plugin
steps (from installed plugins; their text parameters accept placeholders) ·
show an alert on an Alerts widget · play a sound · run a Streamer.bot action ·
VTube Studio hotkey, expression or model · post to Discord.

**Play a sound** reaches you and the stream once each: if the scene captures
desktop audio, the sound plays through your speakers only and the capture
carries it; otherwise it also goes straight into the stream.

Steps run in order; a step that fails stops the run, and the log shows why.

## Placeholders

Use these in chat messages and variable values:

| Placeholder | Value |
|---|---|
| `{user}` | Who caused the event |
| `{message}` | The chat message or event text |
| `{amount}` | The event amount as shown ("500 bits", "420 viewers") |
| `{number}` | The first number in the amount (420), or the number you said in a voice command |
| `{platform}` | Twitch, YouTube, Kick or Facebook |
| `{args}`, `{1}`, `{2}`… | Everything after the command, or one word of it |
| `{var.NAME}` | A variable's value |
| `{payload.field}` | A field of a webhook's JSON body (`{payload.a.b}` for nested fields); tips and effects have fields too ([INTEGRATIONS.md](INTEGRATIONS.md)) |
| `{heartRate}`, `{charityRaised}`, `{charityGoal}` | Current values from integrations, "–" when there is none |

Variables are kept between sessions and listed on the page, where you can
change or delete them. Overlay text widgets can show them: `Deaths: {var.deaths}`.

## Webhooks (scripts and other tools)

For a Stream Deck, use the plugin instead ([INTEGRATIONS.md](INTEGRATIONS.md)).

Choose the Webhook trigger and save: the editor shows the URL
(`http://127.0.0.1:PORT/hook/ID`, this computer only) and a secret, stored in
your system's keychain. Press **New secret** if it leaks.

Every request must be signed:

- `X-Rogue-Timestamp`: the current time in Unix seconds (within 5 minutes)
- `X-Rogue-Signature`: `sha256=` followed by the hex HMAC-SHA256 of
  `timestamp + "." + body`, keyed with the secret

```python
import hashlib, hmac, json, time, urllib.request

url = "http://127.0.0.1:7470/hook/YOUR-WORKFLOW-ID"
secret = b"YOUR-SECRET"
body = json.dumps({"who": "my script"}).encode()
ts = str(int(time.time()))
sig = hmac.new(secret, ts.encode() + b"." + body, hashlib.sha256).hexdigest()
req = urllib.request.Request(url, data=body, method="POST", headers={
    "Content-Type": "application/json",
    "X-Rogue-Timestamp": ts,
    "X-Rogue-Signature": "sha256=" + sig,
})
print(urllib.request.urlopen(req).status)  # 202
```

Answers: **202** accepted · **401** missing, wrong or expired signature ·
**404** no such webhook workflow, or it's turned off · **409** this
signed request was already used.

## Safeguards

- A workflow can have a cooldown; triggers during it are skipped.
- At most 20 runs a minute per workflow, 120 for all workflows together.
- A trigger that arrives while the workflow is still running waits its turn
  (up to 5 wait; more are skipped).
- A workflow never triggers itself (for example "scene changed → switch
  scene"), and chains of workflows triggering each other stop after 3.
- At most 50 steps and 10 minutes of waiting per workflow.
- Turning a workflow off, or deleting it, stops it before its next step.
- A hotkey can belong to one workflow; the replay-buffer shortcut can't be used.
