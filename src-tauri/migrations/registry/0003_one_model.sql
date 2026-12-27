-- 0.13.3 (D-105): one text model. A Mac that picked qwen3.5:9b goes back to the app's default,
-- qwen3.5:4b ('' = default). The 9B stays installed until the owner removes it on the Models page;
-- picking it again later still works. Data only: at most one row's value changes, nothing is deleted.
UPDATE setting
SET value = '', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
WHERE key = 'ollama_model' AND value = 'qwen3.5:9b';
