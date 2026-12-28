# Voice commands

Control Rogue Studio by speaking: "rogue, death counter add one", "rogue,
be right back", "rogue, start recording". Recognition runs on your computer.
Audio isn't recorded or sent anywhere, and only your command phrases can be
recognised; other speech is never turned into text.

![Voice commands](screenshots/voice-commands.png)

## Set up (one minute)

1. Open **Automation**. In the **Voice commands** panel, turn voice on.
2. Press **Download English model** (about 40 MB, once). Other languages:
   open **Voice settings** › Language (Español, Français, Deutsch,
   Nederlands, Italiano, Português).
3. Press **New workflow** › **Voice death counter** (or add a **Voice
   command** trigger to any workflow).
4. Say: **"rogue, death counter add one"**. The Heard list shows what was
   recognised and which workflow ran; the top bar shows **Voice on** while
   the microphone is in use.

## Phrases

- A Voice command trigger can have up to 8 ways to say it ("death counter
  add {number}", "death counter plus {number}").
- **{number}** catches a spoken number from zero to a hundred in the chosen
  language ("add twenty three", "treinta y uno", "quatre-vingt-dix-sept",
  Belgian "septante-deux", "dreiundzwanzig"). Spellings the voice model
  doesn't know are left out automatically. In the steps, `{number}` is
  the number you said, so **Set a variable › Add › {number}** adds it.
- Write numbers as words ("two"), not digits.
- If a word isn't in the language model's vocabulary, the editor says so;
  choose another word.

## Listening modes (Voice settings)

| Mode | How it works | Good for |
|---|---|---|
| **Wake word** (default) | Start each command with the wake word ("rogue, …"; "estudio, …" in Spanish). Speech without it is ignored. | Most streams |
| **Push to talk** | Hold a key (F9 by default) while you speak; works while a game has focus. | Loud games, voice chat |
| **Always** | Phrases work on their own; they need at least two words. | Quiet rooms |

Also in Voice settings: the microphone (any connected one, or the system
default), and **Only act when sure** (default 60%): raise it if commands run
by accident, lower it if they're missed.

## Show the counter on stream

In **Overlays**, add a **Text** widget with `Deaths: {var.deaths}`. It
updates as soon as the variable changes, in Rogue Studio's scenes and in
browser sources.

![Counter on the overlay](screenshots/voice-overlay-counter.png)

## Tips

- Short, distinct phrases work best. Avoid phrases that differ by one
  similar-sounding word.
- Game audio from speakers can confuse recognition: use headphones or
  push-to-talk.
- Voice commands use the same safeguards as other workflows (cooldowns,
  rate limits, run log).

## Problems

| Message | What to do |
|---|---|
| Not included in this build | The build was made without `npm run fetch-voice` (or `fetch-obs`). |
| Download the … voice model to start | Press Download in the Voice panel. |
| Add a workflow with a Voice command trigger | Create one (templates: Voice death counter, Voice: be right back). |
| The model doesn't know "…" | Use another word; for the wake word, choose a common word. |
| The microphone stopped | It was unplugged or taken by another app; choose it again, or turn voice off and on. |
| Push-to-talk key does nothing | Another app may own that key; choose another one. On macOS, global keys may need Accessibility permission. |

Models: [Vosk](https://alphacephei.com/vosk/models) small models, Apache 2.0.
