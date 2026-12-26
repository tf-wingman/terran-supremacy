-- Agent assignments and approvals

CREATE SCHEMA fleet;


CREATE TYPE fleet.phase AS ENUM (
    'Planning', 'Review', 'Building', 'Complete', 'Failed', 'Cancelled'
);


-- Each of the five review sections must be readable when supplied.
CREATE DOMAIN fleet.section AS text CHECK (btrim(VALUE) <> '' AND octet_length(VALUE) <= 32768);


-- Archived briefs survive removal of the project, diagram or individual shapes.
-- Their original IDs are deliberately independent of the current editor tables.
CREATE TABLE fleet.run (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    brief jsonb NOT NULL,
    project_id uuid GENERATED ALWAYS AS ((brief->>'project_id')::uuid) STORED NOT NULL,
    diagram_id uuid GENERATED ALWAYS AS ((brief#>>'{diagram,id}')::uuid) STORED NOT NULL,
    revision bigint GENERATED ALWAYS AS ((brief->>'revision')::bigint) STORED NOT NULL CHECK (revision >= 0),
    provider text NOT NULL CHECK (provider IN ('Codex', 'OpenCode')),
    instruction text NOT NULL,
    baseline_run_id uuid,
    phase fleet.phase NOT NULL DEFAULT 'Planning',
    scope fleet.section,
    specification fleet.section,
    plan fleet.section,
    directives fleet.section,
    checks fleet.section,
    progress text NOT NULL DEFAULT '',
    files text[] NOT NULL DEFAULT '{}' CHECK (array_position(files, NULL) IS NULL),
    directory text,
    preview text,
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    approved_at timestamptz,
    finished_at timestamptz,
    UNIQUE (project_id, id),
    FOREIGN KEY (project_id, baseline_run_id) REFERENCES fleet.run(project_id, id) ON DELETE RESTRICT,
    CHECK (baseline_run_id <> id),
    CHECK ((
        jsonb_typeof(brief) = 'object'
        AND jsonb_typeof(brief->'project') = 'string'
        AND jsonb_typeof(brief->'revision') = 'number'
        AND jsonb_typeof(brief->'selection') = 'array'
        AND jsonb_typeof(brief->'context') = 'array'
        AND jsonb_typeof(brief#>'{diagram,name}') = 'string'
        AND jsonb_typeof(brief#>'{diagram,locked}') = 'boolean'
        AND jsonb_typeof(brief#>'{diagram,nodes}') = 'array'
        AND jsonb_typeof(brief#>'{diagram,links}') = 'array'
    ) IS TRUE),
    CHECK (num_nonnulls(scope, specification, plan, directives, checks) IN (0, 5)),
    CHECK (phase <> 'Planning' OR scope IS NULL),
    CHECK (phase NOT IN ('Review', 'Building', 'Complete') OR scope IS NOT NULL),
    CHECK (phase NOT IN ('Building', 'Complete') OR approved_at IS NOT NULL),
    CHECK (approved_at IS NOT NULL OR (cardinality(files) = 0 AND directory IS NULL AND preview IS NULL)),
    CHECK ((finished_at IS NOT NULL) = (phase IN ('Complete', 'Failed', 'Cancelled')))
);


CREATE INDEX run_active ON fleet.run(created_at DESC, id DESC) WHERE finished_at IS NULL;


CREATE INDEX run_recent ON fleet.run(finished_at DESC, id DESC) WHERE finished_at IS NOT NULL;


CREATE INDEX run_release ON fleet.run(project_id, finished_at DESC, id DESC) WHERE phase = 'Complete';


-- The database owns transition times. The input and proposed documents become
-- immutable before an approval can authorize implementation.
CREATE FUNCTION fleet.guard_run() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' THEN
        IF NEW.phase <> 'Planning' THEN
            RAISE EXCEPTION 'Start a new assignment in Planning';
        END IF;
        IF NEW.baseline_run_id IS NOT NULL AND NOT EXISTS (
            SELECT FROM fleet.run WHERE id = NEW.baseline_run_id AND phase = 'Complete'
        ) THEN
            RAISE EXCEPTION 'A baseline must be a completed release';
        END IF;
        NEW.created_at := clock_timestamp();
        NEW.approved_at := NULL;
        NEW.finished_at := NULL;
    ELSE
        IF (NEW.id, NEW.brief, NEW.instruction, NEW.provider, NEW.baseline_run_id, NEW.created_at)
            IS DISTINCT FROM (OLD.id, OLD.brief, OLD.instruction, OLD.provider, OLD.baseline_run_id, OLD.created_at)
        THEN
            RAISE EXCEPTION 'Assignment inputs are immutable';
        END IF;
        IF NOT (
            (OLD.phase = 'Planning' AND NEW.phase IN ('Planning', 'Review', 'Cancelled', 'Failed'))
            OR (OLD.phase = 'Review' AND NEW.phase IN ('Review', 'Building', 'Cancelled', 'Failed'))
            OR (OLD.phase = 'Building' AND NEW.phase IN ('Building', 'Complete', 'Cancelled', 'Failed'))
        ) THEN
            RAISE EXCEPTION 'Invalid assignment transition from % to %', OLD.phase, NEW.phase;
        END IF;
        IF NOT (OLD.phase = 'Planning' AND NEW.phase = 'Review')
            AND (NEW.scope, NEW.specification, NEW.plan, NEW.directives, NEW.checks)
                IS DISTINCT FROM (OLD.scope, OLD.specification, OLD.plan, OLD.directives, OLD.checks)
        THEN
            RAISE EXCEPTION 'Review documents can be supplied only once';
        END IF;
        NEW.approved_at := CASE
            WHEN OLD.phase = 'Review' AND NEW.phase = 'Building' THEN clock_timestamp()
            ELSE OLD.approved_at
        END;
        NEW.finished_at := CASE
            WHEN NEW.phase IN ('Complete', 'Failed', 'Cancelled') THEN clock_timestamp()
        END;
    END IF;
    NEW.updated_at := clock_timestamp();
    RETURN NEW;
END;
$$;


CREATE TRIGGER guard_run BEFORE INSERT OR UPDATE ON fleet.run
    FOR EACH ROW EXECUTE FUNCTION fleet.guard_run();


-- Record state changes independently of the mutable progress message.
CREATE TABLE fleet.transition (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    run_id uuid NOT NULL REFERENCES fleet.run(id) ON DELETE RESTRICT,
    phase fleet.phase NOT NULL,
    occurred_at timestamptz NOT NULL,
    created_at timestamptz NOT NULL DEFAULT clock_timestamp(),
    UNIQUE (run_id, phase)
);


CREATE FUNCTION fleet.record_transition() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
    IF TG_OP = 'INSERT' OR NEW.phase <> OLD.phase THEN
        INSERT INTO fleet.transition (run_id, phase, occurred_at)
        VALUES (NEW.id, NEW.phase, CASE WHEN TG_OP = 'INSERT' THEN NEW.created_at
            ELSE coalesce(NEW.finished_at, NEW.approved_at, NEW.updated_at) END);
    END IF;
    RETURN NULL;
END;
$$;


CREATE TRIGGER record_transition AFTER INSERT OR UPDATE OF phase ON fleet.run
    FOR EACH ROW EXECUTE FUNCTION fleet.record_transition();
