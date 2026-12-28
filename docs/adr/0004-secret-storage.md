# ADR-0004: Secret storage and log redaction

- Status: Accepted
- Date: 2026-12-19

## Decision

- Stream keys, OAuth access and refresh tokens, and webhook secrets are stored
  only in the OS credential store through the `keyring` crate (v3):
  - macOS: Keychain (`apple-native`)
  - Windows: Credential Manager (`windows-native`)
  - Linux (development only): Secret Service, i.e. GNOME Keyring or KWallet
    (`sync-secret-service`). Amended 2026-12-19 in Milestone 4: the kernel
    keyring lost keys on reboot and failed to write in some containers.
- Keychain service name: `app.roguestudio.desktop`. Entry names are validated
  identifiers such as `destination/<uuid>/stream-key`.
- The database stores only the identifier, never the value.
- `SecretString` has no `Display` or `Serialize` impl, a redacting `Debug`, and
  zeroes its buffer on drop. Secret values never cross IPC back to the
  frontend; the UI will show masked placeholders and offer "replace", not
  "reveal", unless the user explicitly asks to reveal.
- If the store is unavailable, saving a secret fails with a clear error. There
  is no plaintext fallback.
- Every log line goes through `redact::sanitize`, which masks RTMP key path
  segments, secret-named query parameters and bearer/OAuth tokens. This is
  defence in depth; the primary control is never logging secrets.

## Verification

- Unit tests: redaction cases, `Debug` masking, memory-store round trip,
  self-test failure reporting.
- Integration test: a canary secret is never present in the database file.
- `os_keyring_self_test` (ignored by default) exercises the real OS store; run
  it on Windows and macOS. Note: in a sandboxed Linux container without a
  session keyring it fails, and the app reports this honestly.

## Notes

- `keyring` v4 restructured its API around separate store crates; v3 is used
  for now because it is stable and covers both targets. Re-evaluate before
  release.
- macOS may show a Keychain access prompt the first time an unsigned or
  re-signed build accesses an item. Signing (Milestone 8) makes this stable.

## Amendment (Milestone 4)

- Destinations save their key first; if the store refuses, no destination row
  is written (tested with a store that rejects writes).
- Commands return `hasKey` only. The key input is a password field, sent once
  and never read back.
- Verified in the running app: after adding three destinations and streaming,
  the keys were found only in the credential store, not in the database
  (including its WAL) or the log.

## Amendment (Milestone 5)

- Twitch access and refresh tokens follow the same rule (keychain only). In
  the running app they were found only in the credential store after
  sign-in, chat, moderation and giveaways.
