-- Saved cities

CREATE SCHEMA orbit;


-- The station snapshot is committed with its optimistic concurrency token.
CREATE TABLE orbit.station (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    slug text NOT NULL UNIQUE CHECK (length(slug) BETWEEN 1 AND 64),
    revision bigint NOT NULL DEFAULT 0 CHECK (revision >= 0),
    snapshot jsonb NOT NULL CHECK (
        jsonb_typeof(snapshot) = 'object'
        AND snapshot ?& ARRAY['structures', 'links', 'revision', 'sky', 'next_id', 'name']
        AND jsonb_typeof(snapshot->'structures') = 'array'
        AND jsonb_typeof(snapshot->'links') = 'array'
        AND snapshot->'revision' = to_jsonb(revision)
    ),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);


-- Each accepted command has exactly one resulting revision in a station.
CREATE TABLE orbit.construction (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    station_id uuid NOT NULL REFERENCES orbit.station(id) ON DELETE CASCADE,
    revision bigint NOT NULL CHECK (revision > 0),
    command jsonb NOT NULL CHECK (jsonb_typeof(command) = 'object'),
    created_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (station_id, revision)
);



-- Engineering documents

CREATE SCHEMA engineering;


-- Preserve the exact context used to generate a report even after city edits.
CREATE TABLE engineering.report (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    station_id uuid NOT NULL REFERENCES orbit.station(id) ON DELETE CASCADE,
    revision bigint NOT NULL CHECK (revision >= 0),
    subject bigint CHECK (subject > 0),
    action text NOT NULL CHECK (length(action) > 0),
    runtime text NOT NULL CHECK (length(runtime) > 0),
    context jsonb NOT NULL CHECK (jsonb_typeof(context) = 'object'),
    content text NOT NULL CHECK (length(content) > 0),
    created_at timestamptz NOT NULL DEFAULT now()
);


CREATE INDEX report_station_time ON engineering.report(station_id, created_at DESC);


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
