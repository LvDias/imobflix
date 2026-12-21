# Validation before done

Backend (from `backend/`):

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

and regenerate OpenAPI (`make openapi` at the repo root).

Frontend and extension (from their folder): `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`.

`make check` at the root runs all of it. The host is shared with other projects: run only affected tests while iterating, the full suite once before asking for GO, and clean up containers and `target/` when done.
