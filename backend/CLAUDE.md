# Backend

Rust workspace, modular monolith. Rules live in `docs/conventions/`; this file is only an index.

## Layout

| Path | What |
|---|---|
| `Cargo.toml` | workspace, shared dependency versions, lints (`unsafe_code` forbidden, `unwrap_used`/`expect_used`/`disallowed_methods` denied) |
| `clippy.toml` | allows `unwrap`/`expect` in tests only; disallows `OffsetDateTime::now_utc`, `UtcDateTime::now` and `SystemTime::now` outside `shared_kernel::clock`, tests included |
| `deny.toml` | `cargo deny` policy: advisories, permissive licenses, duplicate versions warn |
| `Dockerfile` | multi-stage build, base images pinned by digest, distroless non-root runtime (build context: `backend/`). Dependencies are cached by building stub sources first, no BuildKit needed; a new crate needs its manifest `COPY` and stub there |
| `app/` | binary: config from env, Axum router under `/api`, dev actor layer, outbox dispatcher, migrations on startup, OpenAPI |
| `crates/shared_kernel/` | `clock::now()` (microseconds, like `TIMESTAMPTZ`; use it instead of `now_utc()`), `Actor`, `Channel`, `UseCaseError` (+ HTTP mapping), `PageRequest`/`PageMeta`, outbox (`kernel.outbox`), `AuditEntry` with `AuditChanges` (masks sensitive values), `Storage` (S3 + in-memory) |
| `crates/audit/` | example module: `audit.records`, use cases `register`/`get`/`list`, `GET /api/audit-records[/{id}]`, `audit.recorded` consumer |
| `crates/billing/` | `billing.plans` (seeds the free plan), `billing.subscriptions`, `billing.usage_records`; `GET /api/subscription`; `WorkspaceCreatedConsumer`, `UsageConsumer` |

A module crate follows `docs/conventions/backend-architecture.md` (`enterprise` / `application` / `infra`). Each crate owns its migrations in `<crate>/migrations` and its migration table `<schema>._sqlx_migrations`; `app` runs them in order at startup.

## Key flows

- Request actor: `Actor` is an Axum extractor reading request extensions; missing actor → 401. In Phase 0, `app/src/http.rs` injects a dev actor only when `APP_ENV=development` (`DEV_WORKSPACE_ID`, `DEV_USER_ID`). Phase 1 replaces that layer with real auth.
- Audit: a module writes its change and `AuditEntry::into_event(..)` via `shared_kernel::outbox::publish` in the same transaction. `app/src/dispatcher.rs` locks pending rows (`FOR UPDATE SKIP LOCKED`), hands each one to the consumer of its type in `Consumers`, marks them processed. A failed delivery backs off exponentially (`attempts`, `next_attempt_at`, `last_error`); after `outbox::MAX_ATTEMPTS` it gets `failed_at` and leaves the queue. `audit.records.event_id` is unique, so redelivery stores once.

## Commands (from `backend/`)

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
DATABASE_URL=postgres://postgres:postgres@localhost:55432/postgres cargo test --workspace
cargo deny check
cargo run -p app                                   # needs the vars in ../.env.example
cargo run -q -p app -- healthcheck                 # exit 0 if /api/health on the APP_ADDR port returns 200, else 1
cargo run -q -p app -- openapi > ../frontend/openapi.json
```

Postgres tests use `#[sqlx::test]`: each test gets a throwaway database created from `DATABASE_URL` (the user must be allowed to create databases).

## Read

`docs/conventions/`: `code-rules.md`, `backend-architecture.md`, `usecase-pattern.md`, `errors.md`, `data-conventions.md`, `multi-tenancy.md`, `validation.md`.
