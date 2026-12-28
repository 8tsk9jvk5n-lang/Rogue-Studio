# ADR-0015: Integrations

- Status: Accepted
- Date: 2026-12-23

## Context

Streamers use a Stream Deck, heart-rate monitors, tip and charity services,
Crowd Control, Streamer.bot and VTube Studio. Until now the only ways in were
hotkeys, signed webhooks and plugins.

## Decision

1. **Built in, not plugins.** The plugin sandbox has HTTPS only: no
   websockets, no local addresses, and that is what keeps it safe. These
   services need both. `rogue-studio-integrations` has one module per service
   and a shared supervisor (reconnect 1 s → 60 s, stop on a refused key).
   Settings are described as fields in the core crate, so one form serves all.
2. **Existing paths.** Tips, donations and effects are new kinds of the same
   `Activity` that follows and raids use, so alerts, recent events, triggers
   and plugins get them without special cases. `{heartRate}` and charity
   totals travel with the variables under a prefix no variable can have.
3. **Official interfaces only**, as documented by each service. Rogue Studio
   only listens to Crowd Control; it never answers or refunds an effect.
4. **Heart-rate triggers fire on crossing** the limit, with a margin of 5, not
   on every reading above it.
5. **Stream Deck: a real plugin** made with Elgato's SDK, talking to the local
   server over a websocket.
   - *Pairing instead of signing:* the user allows a device once; the keys and
     the window show the same code. The device gets its own random token;
     Rogue Studio keeps only its hash, and can remove the device.
   - *Web pages are kept out:* browsers always send `Origin`, and any request
     with one is refused, on top of the existing loopback `Host` check.
   - *A fixed list of actions,* not the whole automation model.
   - *Ending a stream needs a long press* by default.
   - The built plugin is checked in, so building the app needs no extra step.
6. **Sounds** play through libobs on their own channels. "You and the stream"
   avoids an echo by using the speakers alone when the scene already captures
   desktop audio.
7. **App keys** (Pulsoid, Crowd Control, HypeRate) can be compiled into
   release builds; otherwise users enter their own.

## Consequences

- Eleven outside interfaces can change; each is one small module with a
  stand-in test.
- A program running as the user could imitate Rogue Studio on the local port
  and receive a Stream Deck token. Such a program could already read the
  Stream Deck's own files, so this isn't defended against.
- Services that only call public web servers (Ko-fi and others) stay out:
  they would need a relay, and Rogue Studio has no servers.
