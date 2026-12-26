SET LOCAL lock_timeout = '3s';

-- Without a role, the invitation only opens the sign-up: the person creates an account of their own and never joins the
-- one that invited them.
ALTER TABLE auth.invitations
    ALTER COLUMN role DROP NOT NULL,
    ADD CONSTRAINT invitations_accepted_role_check CHECK (role IS NOT NULL OR accepted_at IS NULL);
