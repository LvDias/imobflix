ALTER TABLE auth.workspaces
    ADD COLUMN kind TEXT NOT NULL DEFAULT 'individual' CHECK (kind IN ('individual', 'agency')),
    ADD CONSTRAINT workspaces_id_kind_key UNIQUE (id, kind);

ALTER TABLE auth.members
    ADD COLUMN kind TEXT NOT NULL DEFAULT 'individual',
    ADD CONSTRAINT members_workspace_kind_fkey
        FOREIGN KEY (workspace_id, kind) REFERENCES auth.workspaces (id, kind);

CREATE UNIQUE INDEX members_individual_owner_key ON auth.members (user_id)
    WHERE role = 'owner' AND kind = 'individual' AND deleted_at IS NULL;
