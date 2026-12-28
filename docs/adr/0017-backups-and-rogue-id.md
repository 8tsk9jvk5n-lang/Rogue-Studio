# ADR-0017: Backups, and signing in with Rogue ID

- Status: Accepted
- Date: 2026-12-25

## Context

Rogue Studio is one of the Rogue products and has no accounts. The owner wants it connected to Rogue ID, always optional, and what people get from it is a backup of their settings.

## Decision

1. **The backup comes first and needs nobody.** It's a file. The online copy is the same document.
2. **What's in it is a list of columns, not "the database".** A copy of the database file would take viewers' names and everything a later version adds.
3. **Restoring goes through a copy in memory** with the ordinary migrations, so there is one way in which old data becomes new data.
4. **Signing in is standard OpenID Connect in the system browser** (RFC 8252), without a library for it: it's four requests, and the signature check uses `ring`, which is already here.
5. **The addresses are built in** (`option_env!`), like the other services' keys. A build without them has no sign-in at all, not a switched-off button.
6. **Rogue Studio's online backups are a service of their own**, not a part of Rogue ID: that one only says who somebody is.

## Consequences

- Any program on the computer can say that it is Rogue Studio, because it can't keep a secret. So Rogue ID asks every time, and gives no more than a name and picture.
- "No account and no telemetry" in the README became "no account needed and no telemetry". Counting who signs in happens at Rogue ID; the program still sends nothing by itself.
- After putting back a backup the program starts again, because the bot, overlays, automation and engine all read their settings at the start.
