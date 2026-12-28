-- Milestone 10: other apps and services, and paired Stream Decks.
-- Options hold no secrets; tokens and keys are in the OS keychain.
CREATE TABLE integrations (
    service    TEXT    PRIMARY KEY NOT NULL,
    enabled    INTEGER NOT NULL DEFAULT 0,
    options    TEXT    NOT NULL DEFAULT '{}',
    updated_at INTEGER NOT NULL
);

-- Programs allowed to control Rogue Studio over the local connection.
-- Only a hash of each pairing token is kept.
CREATE TABLE control_clients (
    id         TEXT    PRIMARY KEY NOT NULL,
    name       TEXT    NOT NULL,
    token_hash TEXT    NOT NULL,
    created_at INTEGER NOT NULL,
    last_seen  INTEGER NOT NULL
);
