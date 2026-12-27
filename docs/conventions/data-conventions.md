# Data conventions

- IDs are UUID v7. Timestamps are `TIMESTAMPTZ`. Business dates are computed in `America/Sao_Paulo`.
- Tests and dates: a scene that keeps "today" when its file loads may fail in a run that crosses midnight in São Paulo; run it again. A simulated scene that shows "Hoje" or "Amanhã" does not depend on it: `page.clock.setFixedTime`, and the dates of the answers from that same day, as in `agenda.spec.ts`.
- Tests and dates: `current_date` in the SQL of a test is the UTC day, which from 21:00 to midnight in São Paulo is already tomorrow. When a test fails only at night, look there first.
- Money in cents (`i64`), never float. Percentages and rates as decimal (`rust_decimal`).
- `remove` is a soft delete (`deleted_at`). Uniqueness uses partial indexes `WHERE deleted_at IS NULL`.
- Every list is paginated with deterministic ordering (always end the `ORDER BY` with `id`).
- Every change writes an audit record: who, when, through which channel (`web`, `mcp`, `extension`, `import`, `assistant`) and what changed. The exceptions: erasing one's own chat conversation (`assistant.md`), and arranging one's own dashboards (`dashboards.md`). The check of a CRECI writes `auth.creci_check_events` instead, and who of our team opened a case, `auth.creci_case_views`: it is about a person and not an account, and who looked is somebody else (`../product/creci-review.md`).
- The audit `entity` of the `finance` module starts with `FINANCE_ENTITY_PREFIX` (`finance.entry`): only who has `finance:manage` sees those records. Without the prefix, whoever has `audit:read` reads them.
- Encrypt at rest: RG, bank data, Pix keys, 2FA secrets, integration tokens. Encryption context: `<module>.<field>:<owner_id>`, never the context of another module.
- Rate-limit scope: `<module>.<name>`, window of at most 2 days.
- Files are private, served by short-lived signed URLs; validate type by content and limit size.
