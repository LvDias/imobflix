REVOKE ALL ON ALL TABLES IN SCHEMA kernel, audit, auth, billing FROM imobflix_app;
REVOKE ALL ON SCHEMA kernel, audit, auth, billing FROM imobflix_app;

GRANT USAGE ON SCHEMA kernel, audit, auth, billing TO imobflix_app;

GRANT SELECT, INSERT, UPDATE (processed_at, attempts, next_attempt_at, last_error, failed_at)
    ON kernel.outbox TO imobflix_app;

GRANT SELECT, INSERT ON audit.records TO imobflix_app;

GRANT SELECT, INSERT ON auth.workspaces TO imobflix_app;
GRANT SELECT, INSERT, UPDATE ON
    auth.users,
    auth.members,
    auth.verification_codes,
    auth.invitations,
    auth.recovery_codes,
    auth.broker_profiles
    TO imobflix_app;
GRANT SELECT, INSERT, UPDATE, DELETE ON
    auth.rate_limits,
    auth.sessions,
    auth.refresh_tokens,
    auth.two_factors,
    auth.password_recoveries,
    auth.contact_changes,
    auth.notices
    TO imobflix_app;

GRANT SELECT ON billing.plans TO imobflix_app;
GRANT SELECT, INSERT ON billing.subscriptions, billing.usage_records TO imobflix_app;
