-- A dedicated, managed root for a single editable software project.
CREATE TABLE engineering.workspace (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    station_id uuid NOT NULL UNIQUE REFERENCES orbit.station(id) ON DELETE CASCADE,
    root text NOT NULL UNIQUE CHECK (root <> ''),
    files jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(files) = 'object'),
    database_key uuid NOT NULL DEFAULT gen_random_uuid(),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);


-- Persist the exact job and prompt, proposed changes and their review disposition.
CREATE TABLE engineering.run (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    workspace_id uuid NOT NULL REFERENCES engineering.workspace(id) ON DELETE CASCADE,
    revision bigint NOT NULL CHECK (revision >= 0),
    request jsonb NOT NULL CHECK (jsonb_typeof(request) = 'object'),
    scope text NOT NULL CHECK (length(scope) > 0),
    status text NOT NULL CHECK (status IN ('Running', 'Proposed', 'Applied', 'Rejected', 'Succeeded', 'Failed', 'Canceled')),
    activity text NOT NULL DEFAULT '',
    prompt text NOT NULL DEFAULT '',
    message text NOT NULL DEFAULT '',
    paths jsonb NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(paths) = 'array'),
    patch jsonb NOT NULL DEFAULT '[]' CHECK (jsonb_typeof(patch) = 'array'),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    finished_at timestamptz,
    decided_at timestamptz
);


CREATE INDEX run_workspace_time ON engineering.run(workspace_id, id DESC);
