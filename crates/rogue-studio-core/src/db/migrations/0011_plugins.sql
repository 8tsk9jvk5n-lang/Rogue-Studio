-- 0011: installed plugins (Milestone 7). Code lives in the app data folder
-- (plugins/<id>/); secrets from plugin settings live in the OS keychain.
CREATE TABLE plugins (
    id           TEXT    PRIMARY KEY NOT NULL,
    manifest     TEXT    NOT NULL,
    enabled      INTEGER NOT NULL DEFAULT 1,
    granted      TEXT    NOT NULL,
    settings     TEXT    NOT NULL DEFAULT '{}',
    sha256       TEXT    NOT NULL,
    installed_at INTEGER NOT NULL,
    updated_at   INTEGER NOT NULL
);

CREATE TABLE plugin_storage (
    plugin_id TEXT NOT NULL,
    key       TEXT NOT NULL,
    value     TEXT NOT NULL,
    PRIMARY KEY (plugin_id, key)
);
