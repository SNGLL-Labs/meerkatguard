-- Execution Plan MVP: store full proposed content + backup for apply/revert.
ALTER TABLE plan_steps ADD COLUMN new_content TEXT NOT NULL DEFAULT '';
ALTER TABLE plan_steps ADD COLUMN backup_content TEXT;
