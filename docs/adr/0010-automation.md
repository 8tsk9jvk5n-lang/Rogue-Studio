# ADR-0010: Automation workflows

- Status: Accepted
- Date: 2026-12-19

## Context

Milestone 7, part 1: "when something happens, do something", without code.
Examples streamers ask for: thank raiders and switch scenes, count deaths
with a chat command, start recording when the stream starts, a hotkey for a
"be right back" scene, and a Stream Deck or script button that triggers
anything.

Automation can act on the live stream and post in chat as the streamer, so a
mistake (a loop, a flood, a stranger triggering it) has real consequences.

## Decision

1. **A workflow is one trigger, optional conditions and an ordered list of
   steps**, stored as JSON columns in SQLite (migration 0010) and validated
   in `rogue-studio-core::automation` (at most 50 steps, waits totalling at
   most 10 minutes, at most 10 conditions, non-empty names, valid hotkeys).
   No scripting language: steps are a fixed set of typed actions, so a
   workflow can't do anything the app's own buttons can't.
2. **The decision logic is pure and in core** (`Guard`): matching, conditions,
   placeholders, cooldowns, rate limits and loop protection are unit-tested
   without the app. The desktop app (`src-tauri/src/automation.rs`) only
   collects events and performs steps.
3. **Safeguards, always on**:
   - optional per-workflow cooldown;
   - at most 20 runs a minute per workflow and 120 for all workflows;
   - a trigger that arrives while the workflow is running waits its turn
     (up to 5 waiting, extra ones are skipped and logged);
   - every event carries the chain of workflows that caused it: a workflow
     never triggers itself, and chains stop after 3 workflows;
   - turning a workflow off or deleting it stops a running run before its
     next step;
   - every run, step and skip (with the reason) is shown in the run log.
4. **Chat triggers respect roles**: a command or keyword can require
   moderator, VIP, subscriber or broadcaster, using the same role check as
   bot commands. Test messages from the Bot page don't trigger workflows.
5. **Webhooks are local and signed**: `POST http://127.0.0.1:{port}/hook/{id}`
   on the overlay server (loopback only, Host header checked). Each workflow
   has its own secret in the OS keychain (`automation/webhook/{id}`). The
   request must carry `X-Rogue-Timestamp` (Unix seconds, within 5 minutes)
   and `X-Rogue-Signature: sha256=` + HMAC-SHA256(secret, timestamp + "." +
   body); a signature is accepted once (replays get 409). Bodies are capped
   at 64 KB; JSON fields are available as `{payload.field}`.
6. **Hotkeys are global shortcuts** (tauri-plugin-global-shortcut, already
   used for the replay buffer), so they work while a game has focus. A
   hotkey can belong to one workflow only, and the replay shortcut is
   refused; shortcuts the system won't give us are listed on the page.

## Consequences

- Workflows run only while Rogue Studio is open (stated on the page).
- Remote triggers from the internet are deliberately not offered; a tool
  that wants to trigger workflows has to run on the same computer.
- Running code (plugins) is a separate decision, with its own sandbox and
  permissions (M7 part 2).
