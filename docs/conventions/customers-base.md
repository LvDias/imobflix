# Customers base

`crates/customers` is built by several tasks at once (C1–C8 of `product/phase-2.md`). Areas do not import each other; what two of them share is here.

## Tables (`customers.*`)

| Table | Written by | Read by |
|---|---|---|
| `contacts` | C1, and C2/C7 through `contacts::insert` | all |
| `stages` | C2 | C2, C6 |
| `deals`, `deal_parties`, `deal_assignees` | C2, C6, C7, C8, only through `deals::insert` and `deals::update` | all |
| `leads` | C2, C7 | C1 (source filter), C2 |
| `activities` | C3 (records), `deals::*` (history) | C2 (stopped), C3 |
| `follow_ups` | C3 | C1, C2 (next action, late) |
| `labels` | C5 | C1, C2 (filter, cards) |
| `contact_labels`, `deal_labels` | C5 | C1, C2 |
| `deal_checklist_items` | C5 | C2 ("3/7") |
| `contact_documents` | C4 | C1 (criterion 10) |

- The tables of the last five rows exist only as schema: their entity, repository and rules belong to the area. They are in the base because areas that run at the same time read them. A test that needs a row of another area inserts it with SQL.
- New columns come in the area's own migration: `2026122221<task><nn>_customers_<area>.sql`, with `<task>` 01 for C1 to 08 for C8 (`20261222210201_customers_board.sql` is the first of C2). Never edit the base migration after it is merged.
- A new table needs its line in `backend/app/src/grants.sql`. The API may not `DELETE` from an entity table (removal is `deleted_at`), only from `deal_parties`, `deal_assignees`, `contact_labels` and `deal_labels`; those four accept no `UPDATE`.
- Foreign keys carry `workspace_id` (`(workspace_id, contact_id)`), so a row can never point to another workspace. Do the same in new tables, and give the parent `UNIQUE (workspace_id, id)`.
- `customers.search_key(text)` drops case, accents and repeated spaces. `contacts.name_key`, `stages.name_key` and `labels.name_key` are generated with it; compare with `customers.search_key($1)`.
- Columns left for their owner: fee, closing, loss reason and contract link (C6); "Pode ser repetido", forms and consent (C7).

## Writing (`infra/database/*.rs`)

These functions take a connection, so that an area composes them in its own transaction, together with `outbox::publish`.

- `contacts::insert` and `contacts::find` encrypt and decrypt the RG (`customers.rg:<contact id>`). Map the error of any other write to `contacts` with `contacts::document_taken`: 422 on `document`. C1 adds `contacts::update`, which C6 and C8 reuse.
- **History is automatic.** `deals::insert` and `deals::update` compare before and after and write creation, stage, value, people in charge and parties to `activities` in the same transaction. Never insert a history entry by hand. C6 passes `DealUpdate::outcome` (`DealClosed`, `DealLost`, `DealReopened`), which replaces the stage change. No entry holds the fee, a name or an e-mail; what a person typed is only in `body`, the column C8 erases.
- `deals::update` compares the version (`before.version()`) and answers 409. It touches parties and people in charge only when they change, and then locks the contacts that enter or leave before the deal.
- **Before attaching something** to a contact or a deal (activity, follow-up, label, file), call `contacts::hold` or `deals::hold` in the transaction: 404 outside the workspace, and a removal or merge at the same moment waits. A removal or merge takes `FOR UPDATE` on the contact and only then looks for what is attached. Lock contacts before deals, always in order of `id`.
- `deals.position` is unique in its stage among live deals; lower comes first. Whoever chooses a position locks the stage row `FOR UPDATE` first.
- `stages::list` creates the seven first stages on the first use of a workspace. A flow that needs Novo calls it, never a `SELECT` of its own. Fixed stages have fixed positions (0, 1000, 1001), and the ones in between use 1 to 999. Recognize a stage by `StageKind`, never by its name. The first stages have no audit record: nobody chose them, and the public form creates them without an `Actor`.

## Entities and values

- `X::new` and `x.updated(data)` validate; `restore` is only for the database. `updated` also moves the version. Their `Debug` hides personal data; compare entities in tests with `assert!(a == b)`.
- `ContactData::named` is the minimal contact: person, legal basis `pre_contract`, first contact today.
- `LeadSource::parse` accepts `site`, because the database holds it. C1 and C2 answer 422 when a person sends it (criterion 17); only C7 sets it.
- Closed choices are in `value_objects/options.rs` (`as_str`, `parse`, `ALL`).
- `application/audit.rs`: `contact_event(actor, action, before, after)` is the only way to audit a contact. It masks WhatsApp, e-mail and document, and only says that name, RG, address, birth date, notes and the like changed. Entities: `contact`, `deal`, `lead`, `stage`, `activity`, `follow_up`, `label`, `contact_document`, `lead_form`.

## People

`MemberDirectory::list(workspace_id)` returns every person who is or was in the workspace, once, with `is_active` and `is_owner`. The database keeps `user_id` (the one of the `Actor`); the API receives and returns the member's `id`, the same of `GET /members`. Accept only active members in a body. A name of someone who left still comes from here. "Owner or admin" is `customer:manage`.

## Adding an area

1. Folders of the area in `application/usecases/<area>`, `application/repositories/{traits,fakes}`, `infra/database/postgres_<area>_repository.rs`, `infra/http/<area>/mod.rs` with `router(&CustomersContext)` and `ApiDoc`.
2. One line in each `mod.rs`, and in `infra/http/mod.rs` one `.merge(<area>::router(context))` and one `.merge_from(<area>::ApiDoc::openapi())`. These lines are the only expected conflicts; keep both sides.
3. What the area needs from outside goes in a public field of `CustomersContext`, filled in `app/src/main.rs` and in `router_with` of `app/src/tests.rs`: `storage` (C4), limits (a port created by C1 for reveals and reused by C7, over `AuthContext::rate_limiter()`, scope `customers.<name>`).
4. The router already runs under `auth::resolve_client_ip`, so a handler may take `ClientIp`.
5. `lib.rs` allows dead code outside tests while areas are missing. C8 removes that line.

## Tests

`test_support`: `actor(workspace, permissions)`, `encryption`, `full_contact_data`, `deal_data`, `insert_contact`, `insert_deal` (in Novo, with buyers), `activities_of_deal`. Database tests use `#[sqlx::test(migrations = "./migrations")]`; one that publishes events also calls `shared_kernel::migrate(&pool)`. Fakes: `InMemoryStageRepository`, `InMemoryMemberDirectory`.
