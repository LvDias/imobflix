# Delivery

## Order

PO → design (if there is a screen) → backend and QA → frontend and QA → security.

## Tracks (when in doubt, the safer one)

- **Fast:** copy, style, isolated bug, tests. One dev and one reviewer.
- **Normal:** a feature with no money, auth, isolation, migrations or secrets. Dev, reviewer and integration.
- **Full:** everything else, including any change to money, auth, isolation, migrations, MCP or the extension. The whole order above, with `security-qa`.

## Rules

- Every task names: goal, module (`Owns: <module>`), spec and criteria, docs to read, Luan's decisions, and when it is done.
- Different modules may run in parallel, one agent per module. Shared files belong to one integration task at a time.
- Branches hold at most one day of work. Everything enters through a PR. The Maestro merges once CI is green and the required reviews approved (Luan, 2026-12-21). Deploy only with Luan's GO.
- Reversible decisions: decide, record in `docs/delivery/decisions.md`, mention in the summary. Ask before deleting data, publishing anything externally, hiring a paid service or changing a business rule.
- Items marked **[confirmar]** in the brief depend on a third party: verify in official docs before implementing.

## End-of-step summary (pt-BR, to Luan)

What is usable now, what was verified and how, what is missing, and decisions that depend on Luan.
