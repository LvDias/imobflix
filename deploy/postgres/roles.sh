#!/bin/sh
set -eu

: "${POSTGRES_OWNER_PASSWORD:?}" "${POSTGRES_APP_PASSWORD:?}"

psql -v ON_ERROR_STOP=1 --username "$POSTGRES_USER" --dbname "$POSTGRES_DB" <<'SQL'
\getenv owner_password POSTGRES_OWNER_PASSWORD
\getenv app_password POSTGRES_APP_PASSWORD
SET log_min_error_statement = panic;
BEGIN;
SELECT format('CREATE ROLE %I', name) FROM unnest(ARRAY['imobflix_owner', 'imobflix_app']) AS name
    WHERE NOT EXISTS (SELECT FROM pg_roles WHERE rolname = name) \gexec
ALTER ROLE imobflix_owner LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS PASSWORD :'owner_password';
ALTER ROLE imobflix_app LOGIN NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS PASSWORD :'app_password';

REVOKE ALL ON DATABASE :"DBNAME" FROM PUBLIC;
GRANT CONNECT, CREATE ON DATABASE :"DBNAME" TO imobflix_owner;
GRANT CONNECT ON DATABASE :"DBNAME" TO imobflix_app;

SELECT format('ALTER SCHEMA %I OWNER TO imobflix_owner', nspname) FROM pg_namespace
    WHERE nspname IN ('kernel', 'audit', 'auth', 'billing') \gexec
SELECT format('ALTER TABLE %s OWNER TO imobflix_owner', oid::regclass) FROM pg_class
    WHERE relkind IN ('r', 'p') AND relnamespace::regnamespace::text IN ('kernel', 'audit', 'auth', 'billing') \gexec
COMMIT;
SQL
