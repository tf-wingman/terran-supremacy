-- One person's latest browser verdict about a specific rule on a deployment.
CREATE TABLE engineering.observation (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    run_id uuid NOT NULL REFERENCES engineering.run(id) ON DELETE CASCADE,
    rule_key bytea NOT NULL CHECK (octet_length(rule_key) = 32),
    verdict text NOT NULL CHECK (verdict IN ('Works', 'Issue')),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    deleted_at timestamptz,
    UNIQUE (run_id, rule_key)
);
