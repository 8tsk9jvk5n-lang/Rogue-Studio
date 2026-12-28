# ADR-0019: What's coming up

- Status: Accepted
- Date: 2026-12-27

## Context

Rogue Studio had a sign-in with Rogue ID and only used it for backups. Somebody's events, tournaments and work for brands are in other Rogue products, and they'd like to see them before they go live.

## Decision

1. **A question of its own.** Rogue ID has a permission for it, off until somebody switches it on. Backups go on without it.
2. **One service to ask.** The program already talks to the service of the online backups with the token of Rogue ID. That one asks the products, so there's no new address in the program and no key of any product.
3. **A list, not the products.** A title, a day, why it's there, and a button that opens the page in the browser. Writing, joining and handing in stay where they are: the program would be a second place that has to know every rule.
4. **The page of the program never gets an address.** It says which one, and the Rust side opens it.
5. **Only while Overview is on the screen**, through `whileVisible`, like every other timer.

## Consequences

- The README's promise changes: without signing in the program still sends nothing. With it, and with this switched on, it asks for the list while somebody looks at Overview.
- An older service answers 404, and then the list isn't there.
- The service has to be newer than the program, and Rogue ID has to know the permission: update the server first.
