SET LOCAL lock_timeout = '3s';

-- An account that Imobflix suspended. Only Imobflix writes it, outside the API, which reads it and has no permission to
-- change it. It has no term and erases nothing.
ALTER TABLE auth.workspaces ADD COLUMN suspended_at TIMESTAMPTZ;
