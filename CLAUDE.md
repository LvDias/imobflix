# Imobflix

CRM for real-estate brokers (customers, finance, properties, portal publishing), plus an MCP server, a browser extension and, later, a public marketplace. Multi-tenant: each broker account is a `Workspace`.

Talk to Luan in pt-BR. Code, identifiers, commits and docs in English. User-facing text in pt-BR.

## Read first

- `docs/product/brief.md` — scope, business rules and phases (source of truth)
- `docs/delivery/decisions.md` — decisions after the brief; they win
- `docs/conventions/code-rules.md` — non-negotiable rules
- `docs/conventions/delivery.md` — task order, tracks, PRs, summaries

## Layout

| Path | What |
|---|---|
| `backend/` | Rust workspace: `app` binary, `crates/<module>` (see `backend/CLAUDE.md`) |
| `frontend/` | Next.js app (see `frontend/CLAUDE.md`) |
| `deploy/` | Docker and Compose |
| `docs/adr/` | architecture decision records |
| `docs/product/` | brief, phase specs, design system, channel notes |
| `docs/conventions/` | coding and delivery rules, one subject per file |
| `docs/ops/` | running, backups, incidents |
| `.claude/agents/` | agent roles |

## Commands

- `make dev` — start Postgres, RustFS, Mailpit, API and web
- `make check` — every lint, typecheck, test and build
- `make openapi` — regenerate `frontend/openapi.json` and the TS types

## Workflow

Everything enters by branch and PR. The Maestro merges when CI is green and reviews approved; deploy only with Luan's GO. No real data anywhere in the repo.
