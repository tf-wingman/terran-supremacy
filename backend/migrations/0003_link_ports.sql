-- A null side lets routing choose that endpoint, preserving existing links.
ALTER TABLE design.link
    ADD COLUMN from_port text CHECK (from_port IN ('Left', 'Top', 'Right', 'Bottom')),
    ADD COLUMN to_port text CHECK (to_port IN ('Left', 'Top', 'Right', 'Bottom'));
