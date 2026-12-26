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
