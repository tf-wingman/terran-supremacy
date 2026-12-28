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
    (14, 'Note');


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
    FOREIGN KEY (diagram_id, source_node_id) REFERENCES design.node(diagram_id, id)
        ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
    FOREIGN KEY (diagram_id, target_node_id) REFERENCES design.node(diagram_id, id)
        ON DELETE CASCADE DEFERRABLE INITIALLY DEFERRED,
    CHECK (source_node_id <> target_node_id),
    CHECK ((bend_x IS NULL) = (bend_y IS NULL)),
    UNIQUE (diagram_id, ordinal) DEFERRABLE INITIALLY DEFERRED
);


CREATE INDEX link_outgoing ON design.link(diagram_id, source_node_id);


CREATE INDEX link_incoming ON design.link(diagram_id, target_node_id);
