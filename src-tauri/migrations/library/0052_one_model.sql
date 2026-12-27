-- 0.13.3 (D-105): one text model. An agent set to qwen3.5:9b follows the app's model again
-- ('' = follow: agents::model_for reads an empty value as none). Data only: values change, no row is deleted.
UPDATE setting
SET value = '', updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
WHERE key LIKE 'agent_model.%' AND value = 'qwen3.5:9b';
