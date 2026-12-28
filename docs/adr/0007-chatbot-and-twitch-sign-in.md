# ADR-0007: Chatbot and Twitch sign-in

- Status: Accepted
- Date: 2026-12-19

## Decision

- Twitch chat over IRC (TLS, port 6697) with the tags and commands
  capabilities. Without sign-in the client joins anonymously (read-only).
- Sign-in uses the OAuth device-code flow with a **public client registered by
  the user** (dev.twitch.tv, client type Public). No client secret exists, so
  none ships in the app or is stored. Scopes: chat:read, chat:edit,
  moderator:manage:chat_messages, moderator:manage:banned_users.
- Access and refresh tokens are stored only in the OS keychain
  (`twitch/access-token`, `twitch/refresh-token`), validated before
  connecting and refreshed on expiry.
- Message deletion and timeouts use Helix (Twitch retired /delete and
  /timeout chat commands in 2023).
- Bot rules are pure functions of (message, state, clock, randomness), so
  cooldowns, filters, timers and draws are deterministic in tests.
- Giveaway draws use OS randomness with rejection sampling (no modulo bias).
- TLS uses rustls with ring (aws-lc needs CMake/NASM on Windows).

## Consequences

- Each user registers a Twitch app once (two minutes). A Rogue Studio-owned
  client ID can replace this later without changing the flow.
- YouTube and Kick need their own integrations.
