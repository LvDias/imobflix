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
| `property_searches` | `property_match`. Emptied, the row stays, so that its version never repeats | `property_match`, which compares it with the properties by `PropertyDirectory` |
| `labels` | C5 | C1, C2 (filter, cards) |
| `contact_labels`, `deal_labels` | C5 | C1, C2 |
| `deal_checklist_items` | C5 | C2 ("3/7") |
| `contact_documents` | C4 | C1 (criterion 10) |
| `contract_templates` | the templates of contracts | only their own routes (`product/contract-templates.md`) |
| `lead_forms`, `lead_form_consents`, `lead_submissions` | C7 | C1 (consents of a contact), C8 |

- C8 (merge, export, anonymize) touches every table. **A new table or column fails a test of `PostgresPrivacyRepository` until it is treated there and in the list of `customers-privacy.md`.**
- The entity, repository and rules of a table belong to its area. The tables are in the base because areas that run at the same time read them. A test that needs a row of another area inserts it with SQL.
- New columns come in the area's own migration: `2026122221<task><nn>_customers_<area>.sql`, with `<task>` 01 for C1 to 08 for C8 (`20261222210201_customers_board.sql` is the first of C2). Never edit the base migration after it is merged.
- A new table needs its line in `backend/app/src/grants.sql`. The API may not `DELETE` from an entity table (removal is `deleted_at`), only from `deal_parties`, `deal_assignees`, `contact_labels` and `deal_labels`; those four accept no `UPDATE`.
- Foreign keys carry `workspace_id` (`(workspace_id, contact_id)`), so a row can never point to another workspace. Do the same in new tables, and give the parent `UNIQUE (workspace_id, id)`.
- `customers.search_key(text)` drops case, accents and repeated spaces. `contacts.name_key`, `stages.name_key` and `labels.name_key` are generated with it; compare with `customers.search_key($1)`.
- **Pasted text:** a free text, saved or searched, loses the characters without width (U+200B, U+2060, U+FEFF), and in one line a tab becomes a space (`shared_kernel::pasted_text`; the same in the profile, Imóveis and Financeiro). A key, such as `external_reference`, stays as it came. **Limit:** a name saved with one of them before 2026-12-25 is not found by typing it until someone saves the record again.
- Fee, closing, loss reason and contract link are in `customers-closing.md` (C6). `deals.possible_duplicate` is written only by `PostgresSiteLeadRepository` (C7).

## Writing (`infra/database/*.rs`)

These functions take a connection, so that an area composes them in its own transaction, together with `outbox::publish`.

- `contacts::insert` and `contacts::find` encrypt and decrypt the RG (`customers.rg:<contact id>`). Map the error of any other write to `contacts` with `contacts::document_taken`: 422 on `document`. `contacts::update(conn, encryption, before, after)` writes every field, compares the version (`before.version()`), answers 409 and 422 on `document`; C6 and C8 reuse it, with `contact_event` in the same transaction.
- **History is automatic.** `deals::insert` and `deals::update` compare before and after and write creation, stage, value, people in charge and parties to `activities` in the same transaction. Never insert a history entry by hand. C6 passes `DealUpdate::outcome` (`DealClosed`, `DealLost`, `DealReopened`), which replaces the stage change. No entry holds the fee, a name or an e-mail; what a person typed is only in `body`, the column C8 erases.
- `deals::update` compares the version (`before.version()`) and answers 409. It touches parties and people in charge only when they change, and then locks the contacts that enter or leave before the deal.
- **Before attaching something** to a contact or a deal (activity, follow-up, label, file), call `contacts::hold` or `deals::hold` in the transaction: 404 outside the workspace, and a removal or merge at the same moment waits. A removal or merge takes `FOR UPDATE` on the contact and only then looks for what is attached. Lock contacts before deals, always in order of `id`.
- `deals.position` is unique in its stage among live deals; lower comes first. Only `places::choose` picks one: it locks the stage row `FOR UPDATE`, leaves gaps, and spreads the column when a gap is over, without moving the version of the other cards. Call it after the contacts are held and before `deals::insert` or `deals::update` (order of locks: contacts, stage, deals). C6 closes with `Placement::First` in the closed stage and C7 enters at the top of Novo.
- To move a deal, read it again after `places::choose`, as `PostgresDealRepository::place` does: the call may have changed its position.
- `DealRepository::insert` is the only way to create a card: contact (if new), deal, lead and events in one transaction. `deals::remove` is the only removal.
- **`action_id` of `POST /deals`** follows "Sending again after a lost answer", in `customers-activities.md`: a repetition answers the first deal, as it is now, and registers nothing, not even the customer. What is of its own:
  - It is optional, and the screen always sends it. Without it nothing tells a repetition, and two equal requests register two deals.
  - The same code with another content is 409 `refused`, checked before anything else, so a wrong field is not said.
  - The code is not kept, only a hash of it and one of the content made with it (`action_hash`, `action_content_hash`). Without the code nobody gets from the hash to the name or the WhatsApp, so an erasure leaves both there.
  - The code must be only of this request: a new one for each form of a deal, never the one of another record. Follow-ups, activities and entries keep theirs readable, and next to the hash it would let somebody try names and numbers until one matches.
  - "Esta pessoa já está cadastrada?" is asked by the screen, from a search of its own, and never by this route. Before sending again with the same code, the screen must not search: it would find the customer that the first try registered, and a choice there is another content.
- A removed deal keeps its leads, follow-ups, labels and files in their tables: filter `deals.deleted_at IS NULL` when reading them.
- `stages::list` creates the seven first stages on the first use of a workspace. A flow that needs Novo calls it, never a `SELECT` of its own. Fixed stages have fixed positions (0, 1000, 1001), and the ones in between use 1 to 999. Recognize a stage by `StageKind`, never by its name. The first stages have no audit record: nobody chose them, and the public form creates them without an `Actor`.

## Entities and values

- `X::new` and `x.updated(data)` validate; `restore` is only for the database. `updated` also moves the version. Their `Debug` hides personal data; compare entities in tests with `assert!(a == b)`.
- `ContactData::named` is the minimal contact: person, legal basis `pre_contract`, first contact today.
- `LeadSource::parse` accepts `site`, because the database holds it. `LeadSource::chosen_by_person` answers 422 when a person picks it (criterion 17); call it only when the source changes, so that a record that came from the site can be saved again. Only C7 sets it.
- `Funnel` is one funnel of the account, of sales or of rentals (`stages.funnel`, `docs/product/rent-funnel.md`), and holds the rules of its stages (20 at most, fixed ones, names). The funnel of a deal is the one of its stage. `StageRepository::list` gives the stages of both, sales first: who looks for a stage by kind or by name says of which funnel. `stages::save` compares that funnel under lock and answers 409 when someone else changed it. The open stages always use 1, 2, 3… in order.
- Closed choices are in `value_objects/options.rs` (`as_str`, `parse`, `ALL`).
- `application/audit.rs`: `contact_event(actor, action, before, after)` is the only way to audit a contact. It masks WhatsApp, e-mail and document, and only says that name, RG, address, birth date, notes and the like changed. Entities: `contact`, `deal`, `lead`, `stage`, `activity`, `follow_up`, `label`, `deal_checklist_item`, `contact_document`, `lead_form`.

## Contacts (C1)

- **Documents:** `document`, `rg` and `rg_issuer` need `customer:document` to be written or cleared, checked before anything is read or stored. Otherwise the 422 of a repeated CPF would tell an assistant that it exists.
- **Search:** `GET /contacts` takes text and never compares it with a document. `POST /contacts/searches` takes `{ document }`, which needs `customer:document`, or `{ document_or_whatsapp }`, for a number that is both a valid mobile and a valid CPF. The second is open to every reader; without `customer:document` the document does not even reach the query, so answer, time and errors are the same whether it exists or not.
- **Matches:** `POST /contacts/matches` (`{ name, whatsapp, email }`) gives `reasons` among `whatsapp`, `email` and `name`. Never the document. The card (C2) asks the same route.
- **Removal** is refused only by a live deal or file. Follow-ups, activities and labels stay on the removed contact: whoever lists them joins `contacts` with `deleted_at IS NULL`.
- The deals of the record come from `GET /deals?contact_id=` (C2), and labels are written by C5. Days to close ("prazo") is `days_to_close` of `GET /deals/{id}`, from the first contact of the main customer (C6).

## Registered property of a deal (P1c of `product/properties.md`)

- **`property_id` in `POST /deals` and `PATCH /deals/{id}`** copies title, use and type, and the price only into an empty value. A field sent in the same request wins over the copy. Sending the id the deal already has copies nothing again; `null` takes the link away and keeps the text.
- **It is a copy.** Changing, removing or anonymizing the property rewrites no deal, and closing or reopening a deal changes no property. In a closed deal the link is locked with the rest of the property (409 `refused`).
- **Refused with 422 on `property_id`,** with the same words, when the property is of another account, removed, emptied with an anonymized owner or does not exist, and in an agency or with properties turned off. One only for rent has its own words. Without `property:read`: 403.
- `GET /deals/{id}` has `linked_property` (`id`, `code`, `is_removed`, `lacks_owner_in_deal`), null for who does not see properties, and also when the property is not in the database, as after a restore.
- **The deals of a property** are `GET /deals?property_id=`, with the scope of every list of deals. With `stage_id` of the closed stage, `meta.total` says whether one closed.
- The owner of the property never enters the deal by itself. `lacks_owner_in_deal` says that the property has owners and none is in the deal: closing it warns and does not block.
- **Closing records who owns the property at that moment** (`closing_owners`), and keeps their data for 5 years (`customers-privacy.md`), also with `PROPERTIES_ENABLED` off. The owners are held with the other contacts, before the deal. If they changed meanwhile, 409 `conflict` and nothing is closed.
- `customers` knows `properties` only by `PropertyDirectory` and `PropertyLock`, implemented in `app/src/deal_properties.rs`. The lock is taken after the contacts and the deal, at the version that was copied: if the property changed meanwhile, 409 `conflict` and nothing is written.

## Files (C4)

- **Routes:** `GET /contact-documents?contact_id=` or `?deal_id=` (one of them; every file, newest first), `POST /contact-documents?kind=&contact_id=&deal_id=`, `DELETE /contact-documents/{id}`, `POST /contact-documents/{id}/reveals` → `{ data: { url } }`, `POST /contact-documents/{id}/previews` → the file itself. All need `customer:document`.
- **Kinds,** the same keys as `documentKindLabels` of the frontend: `identity`, `cpf`, `proof_of_address`, `proof_of_income`, `marital_status`, `contract`, `other`.
- **Sending:** the body is the raw file, like the profile photo. The name goes in the header `X-File-Name`, as `encodeURIComponent(file.name)`, never in the address, which may reach a log. With `contact_id` and `deal_id` the contact must be in the deal (422 on `deal_id`). A refused file, or the 51st, is 422 on `file`. The permission is checked before the body is read.
- **Limits of sending** (`app/src/uploads.rs`), checked before the body is read: per person and per account in a day, and how many at the same time, in all, per account and per person. They count customer files, the profile photo and the CRECI card together (photos of properties and images of developments and floor plans count apart, together, per person and per hour; a bank statement and the confirmation of its lines, which are not stored files, only take a place among those sent at the same time), and every attempt with permission. Past any of them: 429 with `Retry-After`. A file that does not finish in `FILE_UPLOAD_SECONDS` answers 422 on `file` and gives its place back. The values are the `FILE_UPLOAD*` of `docs/ops/deploy.md`. A new route that takes a file enters `FILE_ROUTES`.
- **Opening** is only for the web channel, writes a `revealed` audit record and is limited to 60 per person per hour, apart from the limit of CPF and RG. The link lasts 2 minutes.
- **The preview of a saved file** has the same permission, channel and 404 as opening it, and its own limit: 300 per person per hour, for the three kinds of file together (customers, properties and rentals). It writes a `previewed` audit record before the first byte leaves, and without the record nothing leaves; one that is cut on the way stays recorded. The API sends the file as it arrives from the bucket, without holding it whole, with the type that was saved, `nosniff`, `no-store` and as an attachment (`FilePreview` of `shared_kernel`). It goes through the API because the page may only read from its own address.
- **Cancelled upload:** the row is written after the file is in the bucket, so whatever the list shows can be opened. A cancel that arrives late leaves the file saved: the client reloads the list.
- **Bucket:** the key is `contact-documents/<document id>.<extension>`, without the name. A failed save never deletes the file, because the row may have been written; the cleanup does. It runs at startup and every 6 hours and deletes what is older than 12 hours and has no live row of the same workspace. It finds workspaces by `contacts`: a file always has a contact, or a deal with one. An account erased whole has none left, so its id is in `erased_accounts`, which the API only reads. It also looks in the individual account of whoever left an agency, where an arrival that failed may leave a file before the first customer.
- **Removing** erases the name and the file at once. Whoever removes a file another way (C8) sets `deleted_at` and `file_name = ''`; the cleanup takes the object.
- A merge (C8) may leave more than 50 files in a contact: the list returns them all, and only sending is refused. A file sent only to a deal disappears from the API when the deal is removed, but stays in the bucket.

## Labels and checklist (C5)

- **Labels:** `GET /labels` gives all of them (at most 50) with `contacts` and `deals`, the numbers for the confirmation of a removal; removed records do not count. `POST /labels`, `PATCH` and `DELETE /labels/{id}`. A repeated name and the limit of 50 are 422 on `name`. `color` is one of `LabelColor`, the same keys as the `--label-*` tokens.
- **On a contact or a deal:** `PATCH /contacts/{id}/labels` and `PATCH /deals/{id}/labels` take `{ add, remove }` and answer the final list. Two people changing different labels never undo each other. A label that is not of the workspace is 422 on `add` or `remove`. It moves no version, so a form that also saves the contact sends two requests.
- **Checklist:** `GET` and `POST /deals/{id}/checklist`, `PATCH` and `DELETE /deals/{id}/checklist/{item_id}`. The order of the list is the order of the items; `position` starts at 1 and past the end means last. Each item has its `version`: text and tick move it, position does not. The limit of 50 is 422 on `text`. "Desfazer" of a removal is a `POST` with the same `text`, `done` and `position`, and gives another `id`.
- Both write under `FOR NO KEY UPDATE` on the contact or the deal, which is stronger than `hold`, and only then lock the labels, in order of `id`. Removing a label locks it and then deletes its rows of `contact_labels` and `deal_labels`.
- **Free text stays out of the audit:** a label name and an item text only appear as changed. Labels on a record are audited on `contact` or `deal`, with `labels_added` and `labels_removed` (ids).
- C6: a closed deal still accepts both; do not lock these routes. C8: a removed item keeps its text in the row, so anonymizing erases `deal_checklist_items.text` of the removed ones too, and a merge moves `contact_labels` with `ON CONFLICT DO NOTHING`.

## Site forms (C7)

| Route | What |
|---|---|
| `GET`, `POST /lead-forms`, `PATCH /lead-forms/{id}` | `workspace:write`. `name`, `intent`, `sites`, `consent_text`, `policy_url`, `is_active`, plus `key`, `policy_name`, `notice`, `is_notice_current` and `consent_version`. The list adds `has_old_code`. A change carries `version` (409). There is no removal, only `is_active: false` |
| `PUT /lead-forms/{id}/key` | `{ version }`. A new key; the old one stops at once |
| `POST /public/lead-forms/{key}/leads` | the site of the broker, without a session |
| `DELETE /deals/{id}/possible-duplicate` | "Não é repetido". 204, also when there was no mark; does not move the version of the deal, and works on a closed one |
| `GET /contacts/{id}/consents` | `customer:read`. `accepted_at`, `page_url`, `form_name`, and the `consent_version` with the `text`, `notice`, `policy_url` and `policy_name` that it showed, newest first. `consent_version` null: no proof, and `note` says it in words, also in the export |

- **Sites** are https origins, 1 to 10. Whatever comes after the domain is dropped, `www` and no `www` are different sites, and an accented domain must arrive in its ASCII form (`new URL(value).origin`).
- **Body of the public route:** the names in `SiteLeadBody` are the ones of the ready code in `product/screens/phase-2-settings.md`. `consent_version` is a **number**; anything else, or a number the form never had, is accepted and stored as null. `submission_id` is a UUID made once for each filled form. `website` is the trap. Fields nobody typed (campaign and UTM) are cut at 120 characters, never refused.
- **Order:** key (404), `Origin` (403), body (422), trap (202), consent and fields (422), repeated `submission_id` (202), limits (429), WhatsApp limit (202), store. A refused body does not count in the limits. All the 202 are the same, so the site never learns who is a customer.
- **What a number showed** is a row of `lead_form_consents`, never changed: text, notice, address of the policy and the public name for its link. A change in any of the first three makes a new number. `policy_name` is the "Nome profissional" of the owner of an individual account (`MemberDirectory::public_name`), taken when the number is made: changing the profile changes no number. The name of the form is internal and never goes to the site. Every new number has the notice of today (`SITE_FORM_NOTICE`), and `update_notice: true` makes one, if the notice or the public name is another, without changing anything else. A form saved before the notice keeps `notice` null until then, because the code on its site shows none: never fill it in the database. The screen writes the code from `notice`, never from a text of its own.
- **`has_old_code`** looks at the leads of the last 30 days, so it stays on for up to 30 days after the new code is pasted.
- **CORS** is answered by the handler, only to the `Origin` registered in that form, never with credentials, also on 408, 422, 429, 503 and a 500 while storing. A 403 or a 404 comes without the header on purpose. So does a 500 with the database down, because then nobody knows which origins are allowed. In these three the site can only show "Verifique sua conexão". It never reads the session. `auth::protection` lets another site write only to this address; a new public route needs its own line there.
- **Limits** (`CustomersContext::site_form_limits`): 5 per IP and hour, 200 per form and day, 3 per WhatsApp, form and day. The last is silent.
- **Where it lands** (`SiteLead::arrive`, decided under a lock per workspace): nobody with the WhatsApp gives a new contact and card; one person keeps their record untouched and joins their open deal of the same intent, or gets a new card; several give a new contact and a card with `possible_duplicate`. "Same intent" is the role in the deal: buyer or co-buyer, seller. With several open deals, the last changed.
- A new contact has source `site` and legal basis `consent`, or `pre_contract` when the site sent an unknown text [confirmar]; a known person keeps theirs; the card is at the top of Novo, with the owner in charge. The actor of the audit is the owner on the channel `system`; the history has no author.
- **An entry from the site is not movement** (`LAST_MOVEMENT` has no `site_form`): nobody is notified of a lead (A12), so a stopped card must stay in "parados" until someone acts.
- Texts typed by a visitor, and `page_url`, are plain text. Never turn them into HTML or links.
- **Abuse:** the key is in the page, so a script outside the browser can forge `Origin` and spend the 200 submissions of the day. The way out is a new key, or turning the form off.
- **The form of the site that we host** is one more row, `lead_forms.is_broker_site`, at most one for each account. It has no route here: `sites` has them, and reaches it by `customers::broker_form`. Every query of the routes above leaves it out, so a new one has to as well. It uses the same `ReceiveSiteLeadUseCase`, limits and proof of consent; its only site is `WEB_URL`, which may be `http` in development. **Its notice is another text,** `BROKER_SITE_NOTICE`, because it stores no campaign: each form numbers its own.
  - **Interest:** the server finds the property and writes `property_of_interest`: "IM-0042 · {title} (para alugar)" or "(para comprar)", and "IM-0042 (o anúncio já tinha mudado)" when it is not on the site any more. The visitor gets the same answer. To buy, a new card is linked to the property with its copy, as "Novo negócio" does; to rent, never, because a deal is only of sale. An open deal that is joined keeps its link and value. When the property changes between the reading and the lock it is read again, up to 3 times, and then the card enters without the link: a lead is never lost because of a property.
  - **E-mail:** the transaction of the lead marks `customers.site_lead_notices`, and `send_site_leads` sends at most one in 15 minutes, without anything of the visitor. `last_sent_at` is the last **attempt**, so one that fails goes again 15 minutes later. `waiting_since` after it is a lead that no e-mail told.
- **For C8:** anonymizing erases `lead_submissions.page_url` and the `body` of `site_form` activities besides the fields of `leads`. The acceptance (date, form, text version) stays as proof. It hangs on the lead, so it follows the lead when contacts are merged.

## People

`MemberDirectory::list(workspace_id)` returns every person who is or was in the workspace, once, with `is_active` and `is_owner`. The database keeps `user_id` (the one of the `Actor`); the API receives and returns the member's `id`, the same of `GET /members`. Accept only active members in a body. A name of someone who left still comes from here. "Owner or admin" is `customer:manage`.

## Reading deals

- `DealQuery` gives the board, the list and the open card. `GET /api/deals` also takes `contact_id` (deals of a contact; each line then has `contact_role`, the role of that contact in it, one per deal by the primary key of `deal_parties`) and `stopped=true&sort=longest_stopped` (Início). `new_leads=true&sort=longest_waiting` is who wrote through a form and has no answer, with `waiting_since` and `waiting_name`, the name of who wrote then: what ends it is in "New leads" of `product/screens/phase-2-agenda.md`, and is decided only in `UNANSWERED` (`postgres_deal_query.rs`).
- **Late** and **stopped** are decided only in `DealCard`. Next action: the open follow-up with the earliest `due_on`, then `due_time` (without a time goes last), then `id`. It is late from the next day on, with or without a time. What keeps a deal moving: the five kinds of record, `stage_changed`, `deal_reopened` and completed follow-ups. Changes of value, people or parties do not. The number of days is `CustomersContext::deal_stopped_after_days`.
- A person in charge who left stays in the table and is not shown; a deal with only such people is in the filter `assignee=nobody`.
- Dates of the API use `iso_date` and `sent_date` of `infra/http/options.rs`: without them `time` writes a list of numbers.
- 409 has two codes: `conflict` (someone else changed it: reload) and `refused` (a rule: show the message).

## Numbers of the dashboards

`customer_numbers(pool)` gives the sums that a dashboard shows (`Measure`), over the same filter as the lists: `push_matching` for deals and `filtered` for contacts, never a copy. `customer:read` is asked before the scope.

- The value is `value_cents` of the deal, never the fee. `without_value` says how many deals have none.
- Months without anything and empty stages come with zero. A period has up to 24 months, and both days count.
- **A deal lost before `lost_on` existed has no day.** With a period it is in none of the groups, and `undated` counts the ones that the person sees. Without a period it is in its reason.
- A customer counts once, by the source of the record. The source filter of the list finds more, because it also looks at the later leads.

The module `properties` has two more, for the same dashboards:

- `property_numbers(pool, is_open_to_agencies)`: how many properties by status, purpose and category, with the filter of the list (`count_by`). By status all of them count; by purpose and category, the available and the reserved ones, as the list opens. A property for sale and rent is in a group of its own.
- **Only properties that the person sees whole count.** In an agency the list shows a broker also the ones of the team, so the number may be lower than the total of the list. `counted` says which ones are in it: all of an individual account, all of the agency, or the ones that the person captures. Who sees none whole, as the assistant of an agency, gets 403 and not zero.
- `rental_month_numbers(pool)`: the same sums as `GET /properties/rental-months/summary`, from the same use case. It asks the same permissions, and an agency gets 404.
- Neither goes through the routes, so whoever calls them checks `PROPERTIES_ENABLED` and `RENTAL_MONTHS_ENABLED`.

For the finance, `rental_fees(pool, workspace_id, record_ids)` says what records of the months earned for the broker, and nothing of the rent or of anybody. It checks no permission (`finance-commissions.md`).

## Adding an area

1. Folders of the area in `application/usecases/<area>`, `application/repositories/{traits,fakes}`, `infra/database/postgres_<area>_repository.rs`, `infra/http/<area>/mod.rs` with `router(&CustomersContext)` and `ApiDoc`.
2. One line in each `mod.rs`, and in `infra/http/mod.rs` one `.merge(<area>::router(context))` and one `.merge_from(<area>::ApiDoc::openapi())`. These lines are the only expected conflicts; keep both sides.
3. What the area needs from outside goes in a public field of `CustomersContext`, filled in `app/src/main.rs` and in `router_with` of `app/src/tests.rs`. `storage` (the private bucket) and `limits` exist: `context.limits.reserve(&[(Limit { scope, max, window }, subject)])` admits all or none, over a rolling window of at most 2 days, and answers 429. The scope is `customers.<name>`; in tests use `InMemoryLimits`.
4. The router already runs under `auth::resolve_client_ip`, so a handler may take `ClientIp`.

## Tests

`test_support`: `actor(workspace, permissions)`, `encryption`, `full_contact_data`, `deal_data`, `insert_contact`, `insert_deal` (in Novo, with buyers), `activities_of_deal`. Database tests use `#[sqlx::test(migrations = "./migrations")]`; one that publishes events also calls `shared_kernel::migrate(&pool)`. Fakes: `InMemoryStageRepository`, `InMemoryMemberDirectory`.
