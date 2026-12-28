-- 0013: a command's cooldown can count per platform instead of across all
-- connected chats (Milestone 9). 0 keeps the old shared behaviour.
ALTER TABLE bot_commands ADD COLUMN cooldown_per_platform INTEGER NOT NULL DEFAULT 0;
