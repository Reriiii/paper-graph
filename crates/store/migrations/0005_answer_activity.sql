ALTER TABLE message ADD COLUMN activity TEXT
    CHECK (activity IS NULL OR (role = 'assistant' AND json_valid(activity)));
