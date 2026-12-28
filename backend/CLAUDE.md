# Backend

Rust workspace, modular monolith. Rules live in `docs/conventions/`; this file is only an index.

## Layout

| Path | What |
|---|---|
| `Cargo.toml` | workspace, shared dependency versions, lints (`unsafe_code` forbidden, `unwrap_used`/`expect_used`/`disallowed_methods` denied) |
| `clippy.toml` | allows `unwrap`/`expect` in tests only; disallows `OffsetDateTime::now_utc`, `UtcDateTime::now` and `SystemTime::now` outside `shared_kernel::clock`, tests included |
| `deny.toml` | `cargo deny` policy: advisories, permissive licenses, duplicate versions warn |
| `Dockerfile` | multi-stage build, base images pinned by digest, distroless non-root runtime (build context: `backend/`). Dependencies are cached by building stub sources first, no BuildKit needed; a new crate needs its manifest `COPY` and stub there |
| `app/` | binary: config from env, Axum router under `/api` (every answer is `no-store`), outbox dispatcher, `auth` background jobs, `migrate` subcommand, `grants.sql` (what the API role may do, table by table), OpenAPI |
| `crates/shared_kernel/` | `clock::now()` (microseconds, like `TIMESTAMPTZ`; use it instead of `now_utc()`), `clock::business_date`/`next_business_day_start` (America/Sao_Paulo), `Actor`, `SignedInUser`, `Channel`, `UseCaseError` (+ HTTP mapping), `PageRequest`/`PageMeta`, outbox (`kernel.outbox`; every event name is a constant of `event_types!`), `AuditEntry` with `AuditAction` (the only actions allowed; the audit screen translates each one) and `AuditChanges` (masks sensitive values), `Document` (CPF/CNPJ), `Encryption` (AES-256-GCM), `ClientIp`, `Storage` (S3 + in-memory) |
| `crates/audit/` | example module: `audit.records`, use cases `register`/`get`/`list`, `GET /api/audit-records[/{id}]`, `audit.recorded` consumer |
| `crates/auth/` | users, workspaces, members, invitations, limits ; broker profile |
| `crates/finance/` | books with access per person, entries, their catalog and audit (schema `finance`); read `docs/conventions/finance-base.md` before touching it; entries (register, split, change, settle, remove, list with totals) in `finance-entries.md`; goals and reserve in `finance-budgets.md`; recurring charges, their payment, the daily e-mail and, off by `AUTO_CHARGES_ENABLED`, the ones that enter by themselves in `finance-charges.md`; opening balances, summary and cash flow in `finance-report.md`; card debts, loans, assets and net worth in `finance-debts.md`; card limit and invoices (pay, undo, move) in `finance-invoices.md`; transfers between books, pairing and reconciliation in `finance-transfers.md`; bank statement (OFX and CSV), preview and confirmation in `finance-import.md`; commissions of closed deals in `finance-commissions.md`; the balance of each account, off by `ACCOUNT_BALANCES_ENABLED`, in `finance-account-balances.md`; undoing a whole import, off by `UNDO_IMPORT_ENABLED`, in `finance-import.md` |
| `crates/properties/` | properties for sale and for rent, only in individual accounts and only with `PROPERTIES_ENABLED` (`docs/product/properties.md`): `/api/properties` (register, list, change, status, remove, restore), `places`, `matches`, `price-changes`, `history`, `photos` (WebP versions; the original is served by no route), `photo-logo` (drawn on every version, `docs/product/photo-logo.md`), `owners` (who owns it, a customer), `of-owner`, `documents` (matrícula, IPTU, plan and other files), `authorizations` (who gave it, the term and the signed file), `authorization-notices`, the months of a rental (`month-control`, `months`, `rental-months`, `rental-month-notices`: with `RENTAL_MONTHS_ENABLED`), `ad-texts` (what the broker copies to each channel, with `AD_TEXTS_ENABLED`: `docs/product/ad-texts.md`), `registry-number` ("matrícula", encrypted as a CPF) |
| `crates/catalogue/` | the catalogue between brokers (`docs/product/catalogue.md`), only with `CATALOGUE_ENABLED` and for the accounts of its list: `/api/catalogue`. It is where an account reads something of another one: read "What crosses two accounts" of that document before touching it. It touches other modules only by the traits of `application/ports.rs` |
| `crates/dashboards/` | the dashboards that each person arranges, in each account: `/api/dashboards`. Read `docs/conventions/dashboards.md` before touching it |
| `crates/billing/` | `billing.plans` (seeds the free plan), `billing.subscriptions`, `billing.usage_records`; `GET /api/subscription`; `WorkspaceCreatedConsumer`, `UsageConsumer` |
| `crates/assistant/` | the chat with Claude: the choice of the owner and the acceptance of each person (schema `assistant`), and the improvement of a text of the profile. Same guide |
| `crates/assistant_tools/` | the catalog of tools of the chat with Claude, reading only, and the call of the API inside the server. Read `docs/conventions/assistant.md` before touching it |
| `crates/customers/` | contacts, leads, deals, funnel stages, board, automatic history and forms of the broker's site (`/api/lead-forms`, `/api/public/lead-forms/{key}/leads`); `/api/stages`, `/api/deals`, `/api/leads`, `/api/contacts` (register, search, matches, reveal, birthdays); activities, follow-ups and timeline (`docs/conventions/customers-activities.md`); closing, losing, reopening and the fee (`docs/conventions/customers-closing.md`); merging, exporting and anonymizing a person (`docs/conventions/customers-privacy.md`); `/api/contact-documents` (files) and their cleanup job; `/api/labels`, labels of contacts and deals, `/api/deals/{id}/checklist`; `/api/contract-templates`, behind `CONTRACT_TEMPLATES_ENABLED` (`docs/product/contract-templates.md`). Read `docs/conventions/customers-base.md` before touching it |

**A channel other than the web reads only what is listed in `app/src/channel_routes.rs`**, and the chat with Claude never writes: read `docs/conventions/assistant.md` before adding a write.

A module crate follows `docs/conventions/backend-architecture.md` (`enterprise` / `application` / `infra`). Each crate owns its migrations in `<crate>/migrations` and its migration table `<schema>._sqlx_migrations`; `app migrate` runs them in order, as the owner role, then applies `app/src/grants.sql`. The API connects as `imobflix_app` and never migrates. **A new table needs its line in `grants.sql`**: a test fails without it.

## Key flows

- Request actor: `Actor` is an Axum extractor reading request extensions; missing actor → 401, or 403 `workspace_required` when there is a `SignedInUser`. `auth::protect` fills them from the session; nothing else does.
- Audit: a module writes its change and `AuditEntry::into_event(..)` via `shared_kernel::outbox::publish` in the same transaction. `app/src/dispatcher.rs` locks pending rows (`FOR UPDATE SKIP LOCKED`), hands each one to the consumer of its type in `Consumers`, marks them processed. It takes only types registered there: an event without a consumer stays pending and untouched, and its name must be on the waiting list of `app/src/tests.rs`. `publish` refuses a name outside `EVENT_TYPES`. A failed delivery backs off exponentially (`attempts`, `next_attempt_at`, `last_error`); after `outbox::MAX_ATTEMPTS` it gets `failed_at` and leaves the queue. `audit.records.event_id` is unique, so redelivery stores once.

## Auth and broker profile

Read `docs/conventions/auth-base.md` before touching `crates/auth`, adding a route or signing people in: request actor, sessions, limits, secrets, notices, cleanups, cookies, broker profile and test helpers.

## Commands (from `backend/`)

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
DATABASE_URL=postgres://postgres:postgres@localhost:55432/postgres cargo test --workspace
cargo deny check
cargo run -p app -- migrate                        # needs MIGRATION_DATABASE_URL and the roles of deploy/postgres/roles.sh
cargo run -p app                                   # needs the vars in ../.env.example
cargo run -q -p app -- healthcheck                 # exit 0 if /api/health on the APP_ADDR port returns 200, else 1
cargo run -q -p app -- openapi > ../frontend/openapi.json
```

Postgres tests use `#[sqlx::test]`: each test gets a throwaway database created from `DATABASE_URL` (the user must be allowed to create databases). Several test binaries at once need more than the default 100 connections, or tests fail with "too many clients": start the test Postgres with `-c max_connections=300`.

## Read

`docs/conventions/`: `code-rules.md`, `backend-architecture.md`, `usecase-pattern.md`, `errors.md`, `data-conventions.md`, `multi-tenancy.md`, `validation.md`.
