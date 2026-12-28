-- Diagram editor

CREATE SCHEMA design;


-- One row serializes edits and provides the optimistic revision for all clients.
CREATE TABLE design.library (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    revision bigint NOT NULL DEFAULT 0 CHECK (revision >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now()
);


CREATE UNIQUE INDEX library_singleton ON design.library ((true));


-- The library order is independent of project names and creation times.
CREATE TABLE design.project (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    library_id uuid NOT NULL REFERENCES design.library(id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> '' AND octet_length(name) <= 256),
    ordinal integer NOT NULL CHECK (ordinal >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (library_id, ordinal) DEFERRABLE INITIALLY DEFERRED
);


-- The first tab is the master. Deferred uniqueness allows swaps in a single edit.
CREATE TABLE design.diagram (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    project_id uuid NOT NULL REFERENCES design.project(id) ON DELETE CASCADE,
    name text NOT NULL CHECK (btrim(name) <> '' AND octet_length(name) <= 256),
    locked boolean NOT NULL DEFAULT false,
    ordinal integer NOT NULL CHECK (ordinal >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    UNIQUE (project_id, id),
    UNIQUE (project_id, ordinal) DEFERRABLE INITIALLY DEFERRED
);


-- Node semantics are stable across rendering modes.
CREATE TABLE design.node_kind (
    id smallint PRIMARY KEY,
    code text NOT NULL UNIQUE CHECK (code <> '')
);


INSERT INTO design.node_kind (id, code) VALUES
    (1, 'User'),
    (2, 'App'),
    (3, 'Server'),
    (4, 'Database'),
    (5, 'Cloud'),
    (6, 'External'),
    (7, 'Queue'),
    (8, 'Cache'),
    (9, 'Worker'),
    (10, 'Rectangle'),
    (11, 'Ellipse'),
    (12, 'Decision'),
    (13, 'Text'),
    (14, 'Note'),
    (15, 'Process'),
    (16, 'Gateway'),
    (17, 'Model'),
    (18, 'Bucket'),
    (19, 'Wallet'),
    (20, 'Success'),
    (21, 'Failure'),
    (22, 'Table'),
    (23, 'Lifeline'),
    (24, 'Frame'),
    (25, 'Phase');


-- Both diagram references must stay inside the same project.
CREATE TABLE design.node (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    project_id uuid NOT NULL,
    diagram_id uuid NOT NULL,
    detail_diagram_id uuid,
    node_kind_id smallint NOT NULL REFERENCES design.node_kind(id) ON DELETE RESTRICT,
    label text NOT NULL CHECK (octet_length(label) <= 512),
    stack text NOT NULL CHECK (octet_length(stack) <= 512),
    note text NOT NULL CHECK (octet_length(note) <= 65536),
    x real NOT NULL CHECK (abs(x) <= 1000000),
    y real NOT NULL CHECK (abs(y) <= 1000000),
    width real NOT NULL CHECK (width BETWEEN 32 AND 4096),
    height real NOT NULL CHECK (height BETWEEN 24 AND 4096),
    locked boolean NOT NULL DEFAULT false,
    color smallint NOT NULL DEFAULT 0 CHECK (color BETWEEN 0 AND 6),
    ordinal integer NOT NULL CHECK (ordinal >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    FOREIGN KEY (project_id, diagram_id) REFERENCES design.diagram(project_id, id)
        ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY (project_id, detail_diagram_id) REFERENCES design.diagram(project_id, id)
        ON DELETE SET NULL (detail_diagram_id) DEFERRABLE INITIALLY DEFERRED,
    CHECK (diagram_id <> detail_diagram_id),
    UNIQUE (diagram_id, id),
    UNIQUE (diagram_id, ordinal) DEFERRABLE INITIALLY DEFERRED
);


CREATE INDEX node_detail ON design.node(project_id, detail_diagram_id) WHERE detail_diagram_id IS NOT NULL;


-- Endpoint keys prevent cross-diagram connections, including during concurrent saves.
CREATE TABLE design.link (
    id uuid PRIMARY KEY DEFAULT uuidv7(),
    diagram_id uuid NOT NULL,
    source_node_id uuid NOT NULL,
    target_node_id uuid NOT NULL,
    label text NOT NULL CHECK (octet_length(label) <= 512),
    note text NOT NULL CHECK (octet_length(note) <= 65536),
    route text NOT NULL CHECK (route IN ('Direct', 'Orthogonal', 'Curve')),
    arrows text NOT NULL CHECK (arrows IN ('Forward', 'Both', 'None')),
    bend_x real CHECK (abs(bend_x) <= 1000000),
    bend_y real CHECK (abs(bend_y) <= 1000000),
    locked boolean NOT NULL DEFAULT false,
    color smallint NOT NULL DEFAULT 0 CHECK (color BETWEEN 0 AND 6),
    ordinal integer NOT NULL CHECK (ordinal >= 0),
    created_at timestamptz NOT NULL DEFAULT now(),
    updated_at timestamptz NOT NULL DEFAULT now(),
    from_port text CHECK (from_port IN ('Left', 'Top', 'Right', 'Bottom')),
    to_port text CHECK (to_port IN ('Left', 'Top', 'Right', 'Bottom')),
    FOREIGN KEY (diagram_id, source_node_id) REFERENCES design.node(diagram_id, id)
        ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY (diagram_id, target_node_id) REFERENCES design.node(diagram_id, id)
        ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
    link_kind text NOT NULL DEFAULT 'Bridge'
        CHECK (link_kind IN ('Bridge', 'Signal', 'Reference', 'Relationship', 'Message', 'Reply')),
    cardinality text[],
    trace jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(trace) = 'object'),
    CONSTRAINT link_multiplicity CHECK (
        (link_kind <> 'Relationship' AND cardinality IS NULL)
        OR (link_kind = 'Relationship' AND arrows = 'None' AND cardinality IS NOT NULL
            AND array_ndims(cardinality) = 1 AND cardinality(cardinality) = 2
            AND cardinality <@ ARRAY['One', 'Optional', 'Many', 'OneOrMore'])
    ),
    CONSTRAINT link_bend_pair CHECK ((bend_x IS NULL) = (bend_y IS NULL)),
    UNIQUE (diagram_id, ordinal) DEFERRABLE INITIALLY DEFERRED
);


CREATE INDEX link_outgoing ON design.link(diagram_id, source_node_id);


CREATE INDEX link_incoming ON design.link(diagram_id, target_node_id);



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
