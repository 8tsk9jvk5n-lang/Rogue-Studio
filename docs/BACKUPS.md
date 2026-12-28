# Backups

Settings › Backup. No backup is made or sent by itself, and nothing here touches a running stream.

## In a file

One JSON document (`rogue-studio.backup`, version 1) with what somebody set up. `crates/rogue-studio-core/src/backup.rs` has the list, table by table and column by column; a test fails when a table or column was added and nobody decided about it.

| In it | Never in it |
| --- | --- |
| Settings, profiles, scene collections, destinations (without key), overlays, automations, chat commands, timers, chat rules, how points are earned, integration options, settings of plugins | Stream keys, sign-ins, passwords, webhook addresses (all in the system's credential store), recordings, stream history, giveaways, paired Stream Decks, plugins themselves, and the pictures and sounds that scenes point to |

Loyalty points and automation variables can hold viewers' names. They only go in when somebody switches that on, and only in a file.

The home folder in paths is written as a placeholder, so paths work under another user name and the file doesn't say what yours is.

## Putting one back

1. The file is read into a database in memory, as the version that made it had it, and brought up to this version by the ordinary migrations. So a backup from an older version works; one from a newer version is refused.
2. Every part of the program reads its own part of it. Anything it couldn't have made: refused, and nothing has changed.
3. How it is now is saved in `backups/before-restoring-<time>.json` in the data folder (the last three are kept).
4. All of it goes in, in one transaction, and the program starts again.

Not while live or recording. Stream keys that are in this computer's credential store stay there, so destinations that come back with the same number still have theirs.

## Online, with a Rogue ID

Only in builds with the two addresses in them (docs/RELEASING.md). Without those the program shows only the file.

- **Signing in** (`crates/rogue-studio-account`): OpenID Connect as RFC 8252 describes it for programs. The person's own browser, PKCE, back to a free port on this computer, `state` and `nonce` checked, the ID token checked against Rogue ID's published keys. There's no secret in the program. Rogue Studio learns a name, and a number that only Rogue Studio knows this person by.
- **Staying signed in**: a refresh token in the system's credential store (`rogue-id/refresh-token`) that changes at every use. The access token (10 minutes) is only in memory. Over after 30 days without use, after a year, when somebody signs out everywhere or takes the access back at Rogue ID, or when the account is suspended or deleted.
- **The backups**: the same document, never with viewers. Rogue Studio's own small service keeps the last five, encrypted. Its code is with the other Rogue products (`rogue-studio-online`). Gone with the account, and 30 days after the access was taken back.
- **What's coming up**: see below.
- No internet, or the service down: a message, and nothing else changes. Only Rogue ID's clear "no" signs somebody out here.

## What's coming up

Overview can show somebody's own next events, matches and work in the other Rogue products: Rogue Events, Rogue Rally, Rogue Agency and Rogue Market. Pressing one opens it in the browser, where they're signed in already.

- Rogue ID asks it apart (`plans.read`), and it's off until somebody switches it on. Without a sign-in or without a yes there's nothing on Overview and nothing is asked.
- The program asks the service of the online backups (`GET /v1/ahead`) while Overview is on the screen, at once and every five minutes. It isn't asked behind a game.
- Titles and times are only in memory. The page gets no addresses: "Open" sends a number, and the Rust side opens the address that belongs to it, only `https`.
- Switching it off, or on, happens at Rogue ID (Connected products). That ends the sign-in here, so somebody signs in again.
- Only the title, the day and why it's on the list. Nothing of Rogue Command, and nothing of a product that's still closed for them.

## Trying it

- `cargo test -p rogue-studio-core backup`, `cargo test -p rogue-studio-account`, and `src/__tests__/backup.test.tsx`.
- Against a real Rogue ID and the real service: `cargo run -p rogue-studio-account --example walk -- <Rogue ID> <online backups>`, and `e2e/online.mjs` in the real program. A debug build takes other addresses from `ROGUE_ID_TEST_URL` and `ROGUE_STUDIO_ONLINE_TEST_URL`.
