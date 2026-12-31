-- Multiple AI provider instances with an explicit active/enabled state.
ALTER TABLE ai_providers ADD COLUMN label TEXT NOT NULL DEFAULT '';
ALTER TABLE ai_providers ADD COLUMN is_active INTEGER NOT NULL DEFAULT 0;
ALTER TABLE ai_providers ADD COLUMN enabled INTEGER NOT NULL DEFAULT 1;

UPDATE ai_providers SET label = kind WHERE label = '';
UPDATE ai_providers SET is_active = 1
WHERE id = (SELECT id FROM ai_providers ORDER BY label, kind LIMIT 1);
