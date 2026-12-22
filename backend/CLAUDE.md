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
| `crates/shared_kernel/` | `clock::now()` (microseconds, like `TIMESTAMPTZ`; use it instead of `now_utc()`), `clock::business_date`/`next_business_day_start` (America/Sao_Paulo), `Actor`, `SignedInUser`, `Channel`, `UseCaseError` (+ HTTP mapping), `PageRequest`/`PageMeta`, outbox (`kernel.outbox`, `WORKSPACE_CREATED`), `AuditEntry` with `AuditChanges` (masks sensitive values), `Storage` (S3 + in-memory) |
| `crates/audit/` | example module: `audit.records`, use cases `register`/`get`/`list`, `GET /api/audit-records[/{id}]`, `audit.recorded` consumer |
| `crates/auth/` | users, workspaces, members, invitations, limits (see "Auth base"); broker profile (see "Broker profile") |
| `crates/billing/` | `billing.plans` (seeds the free plan), `billing.subscriptions`, `billing.usage_records`; `GET /api/subscription`; `WorkspaceCreatedConsumer`, `UsageConsumer` |

A module crate follows `docs/conventions/backend-architecture.md` (`enterprise` / `application` / `infra`). Each crate owns its migrations in `<crate>/migrations` and its migration table `<schema>._sqlx_migrations`; `app` runs them in order at startup.

## Key flows

- Request actor: `Actor` is an Axum extractor reading request extensions; missing actor → 401, or 403 `workspace_required` when there is a `SignedInUser`. In Phase 0, `app/src/http.rs` injects a dev actor only when `APP_ENV=development` (`DEV_WORKSPACE_ID`, `DEV_USER_ID`). Phase 1 replaces that layer with real auth.
- Audit: a module writes its change and `AuditEntry::into_event(..)` via `shared_kernel::outbox::publish` in the same transaction. `app/src/dispatcher.rs` locks pending rows (`FOR UPDATE SKIP LOCKED`), hands each one to the consumer of its type in `Consumers`, marks them processed. A failed delivery backs off exponentially (`attempts`, `next_attempt_at`, `last_error`); after `outbox::MAX_ATTEMPTS` it gets `failed_at` and leaves the queue. `audit.records.event_id` is unique, so redelivery stores once.

## Auth base

`crates/auth` is built by several tasks at once. Areas do not import each other; what two of them share is here.

- **Tables** (`auth.*`): `users` (an unfinished sign-up is a row without `email_verified_at`/`phone_verified_at`; only verified channels are unique), `workspaces`, `members`, `rate_limits`. New columns and tables come in the area's own migration.
- **`AuthContext`** carries the pool, configuration, `Secrets`, `PasswordHasher`, `RateLimiter` and gateways. An area adds `infra/http/<area>/` with `router(&AuthContext) -> Router` and an `ApiDoc`, and one line each in `infra/http/mod.rs`; the `merge` goes before `.layer`, or the route gets no `ClientIp`.
- **Value objects** validate and return 422 on a fixed `field`: `Email` (`email`), `Phone` (`phone`), `Password` (`password`), `Document` (`document`), `Role` (`role`). Their `Debug` hides the value.
- **`Secrets`**: `generate_code`, `generate_token`, `hash`/`verify` (HMAC; `HashPurpose::{Code, Token, Flow, Limit}` keeps the domains apart; include the code's id in the value of a 6-digit code), `encrypt`/`decrypt` (AES-256-GCM, first byte is the key version; the context names field and owner, such as `totp:<user id>`).
- **`PasswordHasher::verify(password, None)`** costs the same as a real check; call it for an unknown e-mail.
- **`RateLimiter`**: `reserve` several `AuthLimits` before the attempt, all or none; `release` if the attempt must not count (successful sign-in, refused send). Subjects are stored as HMAC. For IP limits use `ClientIp::limit_subject()`.
- **Who is calling**: `auth::protect` (`infra/http/protection.rs`) wraps the whole API in `app`. It refuses with 403 any write that is not same-origin (`Sec-Fetch-Site`, or `Origin` against `Host` in old browsers; only the provider webhook is exempt), then reads the access cookie, checks on every request that the session is still active, and inserts `SignedInUser` and, if there is a member, `Member::actor(channel)`. `Actor` in a handler answers 401 when signed out and 403 `workspace_required` without a workspace. Both are plain request extensions in tests.
- **Sessions** (`auth.sessions`, `auth.refresh_tokens`): to sign somebody in, call `AuthContext::session_starter().start(&user, device, now)` and answer with `session_cookies(..)`. It refuses a user with an unverified channel or whose password changed since `user` was read. The access token is a 15-minute EdDSA JWT (`AccessTokenKeys`, `kid` derived from the public key); the refresh token rotates on every use, and reusing a replaced one after `Session::CONCURRENT_REFRESH_WINDOW` ends the session.
- **Current password**: a signed-in form calls `AuthContext::current_password_check().check(&user, password, ip_subject)`: 422 on `current_password`, counted as a failed sign-in.
- **Password** (`auth.password_recoveries`): a change keeps the current session; a reset ends them all and issues no cookie, so the next sign-in goes through `SignInUseCase`, where the second step belongs. A recovery request is answered before the account is looked up. A link dies with a new request, password or e-mail.
- **Two-step verification** (`auth.two_factors`, `auth.recovery_codes`): `TwoFactorCodes` checks app and recovery codes and holds their shared limit; `TwoFactorRepository::consume` spends a code atomically. With it on, sign-in answers `second_step_required` and sets the `second_step` cookie (`application/second_step.rs`), bound to the checked password hash; only `POST /sign-in/second-step` then starts the session. Anything new that signs a person in from a password must respect it.
- **Gateways**: `infra/gateways/` has Resend, Evolution API (`cloud_api`, `baileys`) and Mailpit; `app/src/gateways.rs` picks them from the environment. Failures are `ExternalService` with a fixed code (`WHATSAPP_REFUSED`, `WHATSAPP_NUMBER_UNREACHABLE`, `WHATSAPP_OUTCOME_UNKNOWN`). `EmailMessage::id` is the idempotency key: a new one per code, and no code in the subject. `POST /api/webhooks/evolution` checks a JWT and only logs the status. Setup: `docs/ops/gateways.md`.
- **Links in e-mails** start with `AuthConfig.web_url` (`WEB_URL`, an origin without a final slash). The token goes in the fragment (`/convite#token=...`), so no server or proxy logs it.
- **Workspace, members, invitations** (`usecases/{workspace,member,invitation}`): updates compare the values last read and answer 409 when they changed. Only the owner hands out finance access, by role or by grant. `/api/opened-invitation` keeps the invitation in the `invitation` cookie, so it survives sign-up and sign-in.
- **Cookies**: `infra/http/cookies.rs`, which adds and requires the `__Host-` prefix; pass the name without it. `pending_flow::SIGN_UP` signs the sign-up in progress, issued by sign-up and by sign-in.
- **JSON bodies**: take `Result<Json<T>, JsonRejection>` and use `?`; give text fields `#[serde(default)]`, so a missing one fails in its value object with the right `field`.
- **Tests through `app`**: a write needs the header `sec-fetch-site: same-origin`; the same goes for `curl`.
- **Sign-up** (`usecases/sign_up`): `CodeDelivery` holds limits, codes, sending and the WhatsApp spending ceiling; `auth.verification_codes` has one current code per user and channel. Any new flow that sends phone codes goes through the same `PhoneCodeBudget` limit.
- **Contact change** (`usecases/contact_change`, `auth.contact_changes`): the new address waits there for its code, which goes through `AuthContext::code_delivery(CodeFlow::ContactChange)` and `auth.verification_codes`, like the sign-up ones. A change is open for 30 minutes and only in the session that gave the password. The notice goes to the previous e-mail.
- **Tests**: `test_support` has `context`, `secrets`, `insert_user`, `insert_unverified_user`, `insert_workspace`, `insert_member`, `account_store` and `InvitationFixture` (in-memory).

## Broker profile

- `auth.broker_profiles`, one row per user, created on the first write. The person comes from `Actor::user_id`; the workspace only scopes the audit and the files.
- Six steps (`ProfileStep`), each with its own version: a stale version returns 409 on that step only. Files have no version, the last one wins.
- Until Identificação is saved, `Profile::restore` fills the name from the sign-up and the holder's CPF from the workspace.
- `Profile::missing_publishing_items` is the rule for "ready to publish"; `PublicProfileDto` is the only shape that may leave the account.
- `app/src/storage.rs` writes through `S3_ENDPOINT` and signs URLs for `S3_PUBLIC_ENDPOINT`, the address the browser reaches.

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
