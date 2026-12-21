# Phase 0 — Foundation

Goal: the skeleton every later phase builds on. One command starts everything; one real module (`audit`) goes through every layer and test.

Track: Full (migrations, isolation). Decisions: `docs/delivery/decisions.md` (2026-12-21).

## Scope

### Backend (`backend/`, Owns: shared_kernel, audit, app)

Cargo workspace with `app` and `crates/{shared_kernel,audit}`. No other crates.

`shared_kernel`:
- `Actor` (user id, workspace id, permissions, channel) with `require(permission) -> Result<(), UseCaseError>` and `workspace_id()`.
- `Channel` enum: `web`, `mcp`, `extension`, `import`, `system`.
- `UseCaseError` (thiserror) covering the table in `docs/conventions/errors.md`, and its mapping to HTTP status and the `{ "error": { code, message, field } }` body.
- Pagination: `PageRequest { page, per_page }` (defaults 1 and 20, `per_page` max 100) and `PageMeta { page, per_page, total }`.
- Outbox: `OutboxEvent` (id UUID v7, workspace id, event type, payload JSON, occurred_at) and a Postgres table `kernel.outbox` with `processed_at`, written in the same transaction as the change.
- Storage trait for files (put, presigned get, delete) with an S3 implementation pointed at RustFS and an in-memory fake.
- Audit helper type `AuditEntry` (actor id, channel, action, entity, entity id, changes JSON) that modules publish as an `audit.recorded` outbox event.

`audit` module (schema `audit`):
- Entity `AuditRecord` with `new` and `restore`.
- Repository trait, in-memory fake, Postgres implementation. Table `audit.records`; `event_id` unique so consuming the same event twice stores it once.
- Use cases `register` (called by the outbox consumer with a system actor), `get`, `list` (filters: entity, entity id; ordered by `occurred_at DESC, id DESC`).
- HTTP: `GET /api/audit-records`, `GET /api/audit-records/{id}`. Permission `audit:read`. No write endpoint.

`app`:
- Axum server, config from env, `tracing` (JSON in production, no personal data), `GET /api/health` (checks DB).
- Outbox dispatcher job: polls `kernel.outbox` with `FOR UPDATE SKIP LOCKED`, delivers `audit.recorded` to the audit consumer, marks processed.
- `GET /api/openapi.json` generated with `utoipa`.
- Phase 0 actor: until auth exists (Phase 1), when `APP_ENV=development` the request actor comes from `DEV_WORKSPACE_ID` and `DEV_USER_ID` env vars with `audit:read`; in any other environment every protected route returns 401.
- `sqlx` migrations per module, run on startup.

### Frontend (`frontend/`, Owns: app shell, features/audit)

- Next.js (App Router), TypeScript strict, Tailwind, shadcn/ui, TanStack Query, nuqs, sonner.
- Typed client: `openapi-typescript` generates types from `frontend/openapi.json`; `openapi-fetch` calls `/api` (same origin; Next rewrites `/api/*` to the backend in development).
- Design tokens from `docs/product/design-system.md`, light and dark.
- App shell with the navigation from brief section 11 (items other than Settings are placeholders with an empty state "Disponível em breve").
- Screen `Configurações → Auditoria` (`/configuracoes/auditoria`): paginated table on desktop, list on mobile, page in the URL, loading, empty and error states.
- Brand name in `lib/brand.ts` only.

### Integration (Owns: deploy, Makefile, CI)

- `deploy/compose.dev.yml`: Postgres 18.7, RustFS 1.0.7 (private bucket, console off), Mailpit, API, web.
- Multi-stage Dockerfiles for API and web.
- `Makefile`: `dev`, `check`, `openapi`, `clean`.
- `cargo deny` config and `pnpm audit` in `make check`.
- GitHub Actions on pull requests: backend and frontend checks.

## Acceptance criteria

1. `make dev` on a clean clone (with `.env` copied from `.env.example`) starts Postgres, RustFS, Mailpit, API and web; `GET /api/health` returns 200 and the web opens on `http://localhost:3000`.
2. `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace` pass.
3. The workspace forbids `unsafe_code` and denies `clippy::unwrap_used` and `clippy::expect_used` outside tests.
4. `enterprise` code in `audit` imports none of `sqlx`, `axum`, `tokio`, `serde`.
5. Each `audit` use case has unit tests with fakes, including the permission check failing with 403.
6. A Postgres test proves workspace A cannot list or get workspace B's audit records (404 on get, absent from list).
7. A Postgres test proves an `audit.recorded` event written to the outbox is stored exactly once, even if dispatched twice.
8. List responses have `data` and `meta { page, per_page, total }`; `per_page` above 100 returns 422 with `field: "per_page"`.
9. Each `UseCaseError` variant maps to the status in `docs/conventions/errors.md` with a pt-BR `message`, tested.
10. `make openapi` regenerates `frontend/openapi.json` and the TS types; CI fails if they are out of date.
11. `pnpm lint`, `pnpm typecheck`, `pnpm test` and `pnpm build` pass in `frontend/`.
12. The audit screen shows loading, empty and error states (component tests with MSW) and has no axe violations at 360 px and 1280 px (Playwright).
13. Outside `APP_ENV=development`, `GET /api/audit-records` returns 401.
14. The RustFS bucket is private: an unsigned GET to an object returns 403.
15. `cargo deny check` and `pnpm audit --prod` report no known vulnerability (or each exception is documented with a reason).
16. `security-qa` review has no blocking finding.

## Out of scope

Auth, workspaces, any business module, the MCP server, the extension, production deploy.
