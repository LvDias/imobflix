ALTER TABLE auth.sessions ADD COLUMN active_workspace_id UUID REFERENCES auth.workspaces (id);
