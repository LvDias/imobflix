# Backend architecture

Modular monolith in one Cargo workspace (`backend/`). Each business module is a crate under `backend/crates/`. Binaries: `backend/app` (wiring, middleware, outbox dispatcher, adapters, jobs) and, from Phase 5, `backend/mcp`.

## Module layout

```
src/
├── lib.rs                      # exports only what app uses
├── enterprise/{entities,value_objects}/
├── application/
│   ├── repositories/{traits,fakes}/
│   ├── gateways/ · ports/ · queries/
│   └── usecases/<entity>/      # get.rs, list.rs, register.rs, update.rs, remove.rs
└── infra/{database,http,events,gateways,jobs}/
```

Create only the folders a module actually uses.

## Layer rules

- `enterprise` is plain Rust: no `sqlx`, `axum`, `tokio` or `serde`. Entities have private fields, getters, `new(...)` that validates and `restore(...)` that rebuilds from storage.
- `application` depends only on `enterprise` and `shared_kernel`. Repositories, ports and gateways are `#[async_trait]` traits injected as `Arc<dyn Trait>`, each with an in-memory fake.
- `infra` implements the traits. HTTP handlers hold no business rules.
- A module never depends on another module. Cross-module writes go through events (transactional outbox, idempotent consumers). Cross-module reads go through ports implemented in `app`.
- Each module owns its Postgres schema (e.g. `finance.entries`) and its migrations. No foreign keys and no `JOIN` across modules.
- A migration that changes a table in use begins with `SET LOCAL lock_timeout = '3s';`. Without it, the migration waits for a busy table without a limit. `app migrate` tries that error again, every 5 seconds for up to 2 minutes, and stops at once on any other (`app/src/migration.rs`). It prints only the message of an error, never its detail, which may show a value of a row. The message itself may show one when a conversion fails, so a migration that converts data of a row checks it before, and stops without showing the value.

## Stopping

On SIGTERM or SIGINT, `app/src/shutdown.rs` stops accepting connections, waits up to 8 seconds for the requests that are running and ends the process, before the 10 seconds after which Docker kills it. A response that may last longer follows `Stopping` and ends by itself. The jobs of `tokio::spawn` are not waited for: write each step as one transaction that may be cut at any point and done again. Known limit: the e-mail to recover a password leaves in a loose task after the answer, so a stop in that instant loses it, and the person asks again. Known limit of the chat: when the person had just closed the response, or a step takes longer than the 8 seconds, the whole reserve stays charged and what was shown is not stored.

See `usecase-pattern.md`, `errors.md`, `data-conventions.md`, `multi-tenancy.md`.
