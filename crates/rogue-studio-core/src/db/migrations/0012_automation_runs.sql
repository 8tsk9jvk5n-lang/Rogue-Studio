-- 0012: the automation run log, kept across restarts (Milestone 9). Holds
-- the most recent runs only (see automation::RUN_LOG_CAP).
CREATE TABLE automation_runs (
    seq           INTEGER PRIMARY KEY NOT NULL,
    at            INTEGER NOT NULL,
    workflow_id   TEXT    NOT NULL,
    workflow_name TEXT    NOT NULL,
    trigger_text  TEXT    NOT NULL,
    outcome       TEXT    NOT NULL,
    steps         TEXT    NOT NULL
);
