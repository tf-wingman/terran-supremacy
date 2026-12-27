-- Loops are real links. Existing diagrams keep their automatic bridge routing.
ALTER TABLE design.link DROP CONSTRAINT link_check;

ALTER TABLE design.link RENAME CONSTRAINT link_check1 TO link_bend_pair;

ALTER TABLE design.link
    ADD COLUMN link_kind text NOT NULL DEFAULT 'Bridge'
        CHECK (link_kind IN ('Bridge', 'Signal', 'Reference', 'Relationship', 'Message', 'Reply')),
    ADD COLUMN cardinality text[],
    ADD COLUMN trace jsonb NOT NULL DEFAULT '{}' CHECK (jsonb_typeof(trace) = 'object'),
    ADD CONSTRAINT link_multiplicity CHECK (
        (link_kind <> 'Relationship' AND cardinality IS NULL)
        OR (link_kind = 'Relationship' AND arrows = 'None' AND cardinality IS NOT NULL
            AND array_ndims(cardinality) = 1 AND cardinality(cardinality) = 2
            AND cardinality <@ ARRAY['One', 'Optional', 'Many', 'OneOrMore'])
    );
