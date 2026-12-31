# Privacy

Rogue Studio is made by Rogue Infinite. It has no telemetry, no adverts and
needs no account. This page lists every way it uses the network.

## What it does by itself

These happen without you setting anything up:

- **Streaming services and game capture lists (OBS components).** When
  Rogue Studio starts, two parts of OBS that it uses (its list of streaming
  services, and its list of games that need special handling for game capture)
  download updated versions of those lists from OBS's servers
  (obsproject.com), the same way OBS Studio does. Nothing about you or your
  stream is sent, beyond what any download carries (your IP address and the
  program's version). This can't be switched off yet.
- **Update check.** In releases that can update themselves, Rogue Studio asks
  this project's GitHub releases whether there is a newer version once, shortly
  after it starts. Only that request is sent (your IP address and the program's
  version). Switch it off in **Settings › Updates**. Version 0.1.0 can't update
  itself, so it doesn't check.

## What it does only when you ask

- **Your streaming platforms and chats** (Twitch, YouTube, Kick, Facebook and
  any RTMP server you add): video goes to the servers you choose; chat, alerts
  and viewer counts come from the platforms you sign in to.
- **Web pages you add to a scene.** They open like in a browser: that site
  sees your internet address, and may keep cookies on your computer. The
  address you paste is saved with your scenes, so it's also in your backups
  and in a scene collection you export. Such a link often has a private code
  in it: treat it like a password.
- **Titles and categories.** Only when you open *Title & category* or save
  there, Rogue Studio asks the platforms you signed in to.
- **Integrations you connect** (for example Pulsoid, HypeRate, Crowd Control,
  Tiltify, Extra Life, Discord, VTube Studio): only after you connect them,
  and only with that service.
- **Downloads you start**: voice-recognition models (alphacephei.com) and
  plugins from addresses you choose.
- **Plugins** reach only the websites you allowed when you installed them.
- **Rogue ID and online backups** (Settings › Backup): only if you sign in,
  which happens in your own browser. A backup goes online only when you press
  the button, and never holds your stream keys, platform sign-ins or (unless you
  choose) your viewers' names. "What's coming up" on Overview asks for your own
  upcoming events only if you switch it on.
- **Crash reports** are saved on your computer and never sent. You can choose
  to copy one or open a pre-filled issue on GitHub, which you review before
  posting.

## What stays on your computer

Settings, scenes, workflows, the chat bot's data and recordings stay on your
computer. Stream keys and sign-ins are kept in your system's keychain
(Windows Credential Manager, macOS Keychain) and are removed from logs.

The overlay server that browser sources use listens on this computer only
(127.0.0.1).

## Other services

When you stream to or connect a service, that service's own privacy policy
applies to what it receives.

## Questions

Open an issue: https://github.com/8tsk9jvk5n-lang/Rogue-Studio/issues
