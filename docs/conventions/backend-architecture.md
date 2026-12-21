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

See `usecase-pattern.md`, `errors.md`, `data-conventions.md`, `multi-tenancy.md`.
