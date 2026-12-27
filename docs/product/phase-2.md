# Phase 2 — Customers

**Status: ready for review by the Maestro.** Track: Full (isolation, migrations, personal documents, public endpoint).

Goal: a broker registers each person once, runs every deal on a board from Novo to Fechado or Perdido, never loses a next action, and receives leads from their own site. Closing a deal tells `finance` what was agreed.

Sources: `docs/delivery/decisions.md`, which wins over the brief; brief sections 6, 11, 12 and 13; screens in `docs/product/screens/` (Phase 2 files). Choices the brief leaves open are marked `(An)` and recorded as A1–A26 under "Assumed by Maestro (Luan may revisit)" in `decisions.md`.

## User stories

1. As a broker, I register a customer with only name and WhatsApp, on my phone, while still talking to them.
2. As a broker, I am told when the person already exists, so that nobody is registered twice.
3. As a broker, I see everything about a person in one place: data, deals, timeline, documents and birthday.
4. As a broker, I move deals on a board by dragging, by keyboard or by the "Mover para" menu.
5. As a broker, I open a card and find description, checklist, comments, attachments, date, people and history.
6. As a broker, I see which deals are late or stopped, and what I must do today.
7. As a broker, I close a deal with several buyers, seeing exactly which data is missing.
8. As a broker, I record why a deal was lost.
9. As an owner, I adapt the funnel stages to the way I work.
10. As an owner, I connect the forms of my site, so that each visitor becomes a card in Novo.
11. As an owner, I answer a person who asks for a copy or for the removal of their data.
12. As an assistant, I help with customers without seeing their documents or the broker's fee.

## Scope

### `customers` module (schema `customers`)

| Entity | Notes |
|---|---|
| `Contact` | person or company, once per workspace |
| `Lead` | origin of the interest; belongs to one contact and one deal |
| `Deal` | the card on the board |
| `DealParty` | contact + `buyer`, `co_buyer` or `seller` |
| `Stage` | funnel column of the workspace |
| `Label` | name and color, used on contacts and deals |
| `Activity` | call, message, visit, proposal, note; plus automatic entries |
| `FollowUp` | next action |
| `ContactDocument` | file of a contact, of a deal, or of both |
| `DealChecklistItem` | the `DealChecklist` of the brief: one ordered list per deal |
| `LeadForm` | public form: key, allowed sites, consent text |

- **Every card is a `Deal`, and every deal starts from a `Lead`** (A1). Creating a card creates the lead and the deal, and the contact if it is new, in one transaction. There is no separate list of leads: they are the cards in Novo.
- The property is typed text in this phase (title, development, floor plan, use, type). Phase 4 links the real property.
- Member names come from a port implemented in `app` over `auth`.

### Frontend

| Route | Screen |
|---|---|
| `/` | Início: today's follow-ups, stopped deals, birthdays |
| `/negocios` | board, or list with `?ver=lista` |
| `/negocios/{id}` | the open card |
| `/clientes`, `/clientes/{id}` | contact list and record |
| `/agenda` | calendar, follow-ups and birthdays, reached from Início and Negócios |
| `/configuracoes/funil` | stages (read-only without `workspace:write`) and labels |
| `/configuracoes/formularios` | site forms |

## Acceptance criteria

### Contacts

1. A contact is created with only name and WhatsApp. The number is stored in E.164; +55 is the default and other countries are accepted. An invalid value returns 422 with `field`.
2. A contact has: type (person or company), name, WhatsApp, e-mail, CPF or CNPJ, RG and issuer, birth date, marital status, profession, address, profiles (comprador, vendedor, investidor; more than one allowed), labels, notes, first contact date, source, legal basis and `external_reference`.
3. CPF and CNPJ have valid check digits, and CNPJ accepts the alphanumeric format, with the same rules and test cases as Phase 1.
4. A CPF or CNPJ belongs to one contact per workspace, also under two simultaneous requests. **In an agency, from T3 on,** it may exist once for each broker who brought the customer and, among the agency's customers, once per person in charge, and nobody learns about a record they cannot see (`accounts-and-team.md`, criteria 27 and 29; decision of 2026-12-23). The 422 on `document` tells a user of that workspace that the document is already registered, and a separate lookup returns that contact. Another workspace can hold the same document and learns nothing about it.
5. Before saving a contact or a card, the API returns likely matches by WhatsApp or e-mail (exact) or by name (ignoring case and accents), at most 5. The user picks one or creates a new contact on purpose. WhatsApp and e-mail are not unique, because couples share them (A2).
6. Age is calculated from the birth date in `America/Sao_Paulo`, returned by the API and never stored. Days to close ("prazo") is the close date minus the first contact date, and there is none while the first contact is after the closing.
7. The list is paginated and filters by text (name, WhatsApp or e-mail), profile, label and source (of the contact or of any of its leads). Filters and page live in the URL. Searching by the whole CPF or CNPJ requires `customer:document` and goes in the body of a POST: the number never enters the page address, a query string or a log (A26).
8. The record shows data, deals, timeline, follow-ups and documents. The timeline joins the activities of the contact and of its deals, newest first, paginated.
9. Contact and deal updates are partial and carry the version: an omitted field keeps its value, `null` clears it. Two people editing the same record: the second save returns 409 and overwrites nothing.
10. Removing a contact is a soft delete and returns 409 while the contact is in a deal or has a document, with one text for both cases, so that someone without `customer:document` does not learn that files exist.
11. **Unir cadastros** (A3): owner or admin picks which of two contacts stays. In one transaction, deals, leads, activities, follow-ups, documents and labels move to it, its empty fields are filled from the other, and the other is removed. Its own filled fields never change. When both have a CPF or CNPJ and they differ, it returns 422. A deal that had both keeps one party, with the strongest role in the order `buyer`, `co_buyer`, `seller`; if one was buying and the other selling, it returns 422 naming that deal. A contact in a closed deal may be merged: the closing data does not change.

### Sensitive data

12. RG is encrypted in the database. CPF, CNPJ and RG are returned masked, with only the last 2 characters. Revealing one requires `customer:document`, goes through the web channel only and writes a `revealed` audit record.
13. Reveals are limited to 30 per person per hour, as in the broker profile, counted separately.
14. Audit `changes` mask WhatsApp, e-mail, CPF and CNPJ, and record only that RG, address, birth date, notes and other private fields changed. A test looks for the original values in `kernel.outbox` and `audit.records`.
15. No log contains name, WhatsApp, e-mail, document, free text or file name.

### Leads

16. A lead stores intent (buy or sell), source, campaign, the five UTM fields, property of interest, down payment available, desired installment, message, date and `external_reference`. Money is in cents.
17. Sources: Orgânico, Anúncio, Recompra, Ação, Lista da imobiliária, Site, Outro (A4). Without a choice, the source is empty and shown as "Não informada". Site is set only by the public form.
18. The open card shows the data of its leads.

### Funnel stages

19. A workspace has, from its first use, Novo, Em contato, Visita, Proposta, Documentação, Fechado and Perdido, in this order, without duplicates under simultaneous first requests. Workspaces created in Phase 1 get them too.
20. Owner and admin create, rename and reorder the stages between Novo and Fechado. Names are unique, ignoring case and accents, with 1 to 40 characters; at most 20 stages (A5).
21. Novo, Fechado and Perdido cannot be renamed, moved or removed (422). Novo is always first; Fechado and Perdido are always the last two.
22. An intermediate stage can be removed only when it has no deals; otherwise 409 says how many it has (A5).
23. Renaming Documentação keeps its behavior in criterion 39, which follows an internal mark and not the name.

### Board

24. The board shows one column per stage, with its number of cards, and one card per deal. Each column loads 30 cards at a time.
25. A card shows customer, property, value, labels (color and name), next action and people in charge. It is highlighted, with icon and text and not only color, when it is late or stopped.
26. **Late**: the earliest open follow-up is late (criterion 50), or the due date of an open deal is before today. **Stopped**: the deal is in an open stage and had no activity, stage change or completed follow-up in the last 7 days (A6). The number of days is a configuration value. Closed and lost deals are neither (A25).
27. Quick creation, at the top of any open column, asks for name and WhatsApp and puts the new card at the top of that column, with the person as `buyer`; the role can be changed in the card (A23). Likely matches appear as in criterion 5; choosing one creates the card for that contact.
28. A card can be dragged between columns and within a column. The order is saved in the workspace and is the same for everyone. While filters are on, the card goes right after the visible card above it.
29. A move carries the version the user saw. If someone else moved or changed that card, the API returns 409, nothing is overwritten, and the board shows the current state with a message. Moves of different cards in the same column do not conflict. A test runs 20 simultaneous moves and ends with no lost card and no repeated position.
30. Everything that dragging does also works by keyboard only, with each step announced to screen readers, and by the "Mover para" menu, which offers the stage and the position (first or last). At 360 px the menu is the main way to move.
31. Filters by person in charge (including nobody), label, source and property text, plus search by customer name. They live in the URL, except a CPF or CNPJ (criterion 7), and apply to the board and to the list.
32. The list view is paginated, has the same filters plus stage, and sorts by last change, value or due date.
33. The board shows changes made by others within 30 seconds or when the window gets the focus back. The refresh waits while a card is held or a dialog is open.

### Open card

34. The open card has description, checklist, comments, attachments, due date, people in charge, labels, parties, property, values, lead data and history. Each part saves on its own; two people editing the same part get criterion 9.
35. A deal has 0 or more people in charge, all current members (A7). Whoever creates the card is the first; for a card from a public form, it is the owner. When a member leaves the workspace, their name stays in the history, the deal keeps the rest, and a deal with nobody left appears in the "Sem responsável" filter.
36. The checklist has items that can be added, edited, ticked, reordered and removed, at most 50. The card shows "3/7".
37. A deal always has at least one contact, each with a role, and accepts up to 20 per role. The same contact appears once per deal. The first `buyer` is the main customer shown on the card; in a deal with no buyer, it is the first `seller`.
38. **One person, one record:** a flow creates a deal with three buyers, one of them already registered, and ends with exactly two new contacts.
39. The deal lists what is missing to close (criterion 41), by contact and field. The list is highlighted from Documentação on; if that stage was removed, it is always highlighted.
40. The history shows, with author and time: creation, stage changes, people in charge, parties, value, closing, loss and reopening. It is written in the same transaction as the change and cannot be edited. It never shows the fee to someone without `deal:close`. It does not depend on `audit:read`.

### Closing, losing and reopening

41. Closing requires: property title; sale value above zero; fee; close date not in the future; at least one `buyer`; and, for each `buyer` and `co_buyer`, CPF, RG and full address, or CNPJ and full address for a company. Anything missing returns 422 with the list by contact and field, and the deal stays where it was. Sellers and the contract file are not required (A8).
42. The user types the fee as an amount or as a percentage, and the other is calculated. The amount is rounded half up to the cent; the percentage has up to 4 decimal places. When the percentage was typed, changing the sale value recalculates the amount; when the amount was typed, it recalculates the percentage. No default rate exists. Test cases: 2.6% of R$ 350.000,00 is R$ 9.100,00; 2.5% of R$ 1.234,60 is R$ 30,87; R$ 10.000,00 over R$ 333.333,33 is 3.0000%. Zero is accepted when typed; above the sale value is 422 (A9).
43. Dropping a card on Fechado opens a confirmation with value, fee, close date and what is missing. The missing CPF, RG and address of each buyer can be filled right there: each person is saved on their own record, separately, and stays saved if the closing is cancelled. Cancelling returns the card to its place, and the deal does not change. The closing request carries property title, sale value, fee (and which of the two was typed), close date and version.
44. Closing publishes exactly one `deal.closed`, in the same transaction, as in "Event contract". A double click or a repeated request publishes one event.
45. A closed deal has parties, sale value, fee, close date and property locked (409). Comments, checklist, follow-ups, labels and documents still work.
46. Whoever has `deal:close` can reopen a closed deal, with a reason, to any open stage (A10). It publishes `deal.reopened`. Closing again is a new closing, with a new `closing_id`.
47. Dropping on Perdido opens a confirmation that requires a reason: Preço, Crédito não aprovado, Comprou com outra pessoa, Desistiu, Sem resposta or Outro, the last with a text (A11). A lost deal can go back to any open stage; the previous reason stays in the history.
48. A closed deal cannot go straight to Perdido, nor be removed: reopen it first. A lost deal cannot go straight to Fechado: move it to an open stage first. Each returns 409. Removing any other deal is a soft delete and keeps the contacts.

### Activities, follow-ups and agenda

49. A user records call, message, visit, proposal (with optional amount) or note, on a contact or on a deal, with a date and time that is not in the future. Comments on the card are notes. The author, the owner and the admin can edit or remove it; others get 403.
50. A follow-up has an action, a date, an optional time, one person in charge, a contact, and optionally a deal. A deal can have several open ones; the next action is the earliest. With or without a time, it is late only from the next day on, in São Paulo; until then it is of today.
51. Completing a follow-up asks for an optional result, which becomes an activity, and offers to create the next one.
52. The agenda shows late, today and next follow-ups, starting with the user's own and with a filter for other people. The open follow-ups of someone who left the workspace appear to the owner and the admin as "Sem responsável" and can be handed over.
53. The agenda shows the birthdays of the next 30 days, across the turn of the year. A February 29 birthday appears on February 28 in common years.
54. Início shows today's and late follow-ups of the user, today's first, stopped deals (their own paginated read, longest stopped first) and today's birthdays, each with a link (A22). Each block loads and fails on its own, because other modules will add blocks later.
55. Follow-ups give no e-mail or WhatsApp in this phase (A12).

### Documents

56. Files are PDF, JPG, PNG or WebP up to 20 MB, checked by content and not by extension (422 otherwise), at most 50 per contact or deal (A13). Kinds: RG ou CNH, CPF, Comprovante de endereço, Comprovante de renda, Estado civil, Contrato, Outro.
57. Documents are stored in the private bucket. Listing, sending, opening and removing them requires `customer:document`; without it, the API returns 403 and the screen does not show the section. They open through a signed URL that lasts 2 minutes, and each opening writes a `revealed` audit record. The small preview in the list comes through the API, and each one writes a `previewed` record.
58. A file removed, or sent and never saved, leaves the bucket within a day. A test proves that the cleanup never touches a file in use, of this or another workspace.
59. A deal also accepts a contract link (`https` only), because current records have links instead of files. Reading and writing it requires `customer:document`.

### Site forms

60. Owner and admin create a form with name, intent ("Quero comprar" or "Quero vender"), allowed site addresses and consent text, which comes with a suggestion. They can turn it off and replace the key; the old key stops working at once. The key identifies the form and is not a secret.
61. `POST /api/public/lead-forms/{key}/leads` receives name, WhatsApp, optional e-mail, message, property of interest, down payment, installment, campaign, UTM, page address, consent with the version of its text, and a `submission_id`. It creates the contact, the lead with source Site and the card at the top of Novo. The person enters as `buyer` in "Quero comprar" and as `seller` in "Quero vender".
62. Without the consent, the answer is 422 and nothing is stored. With it, the lead stores the text version, time and page address. Changing the text, the notice under it or the address of the broker's privacy policy creates a new version and keeps the old ones, which the site may still be showing. A version that this form never had does not lose the lead: it enters without proof of the text, and says so (changed on 2026-12-23).
63. If exactly one contact of the workspace has the same WhatsApp, the lead goes to it, without changing its data. If that contact has a deal with the same intent in an open stage, the lead joins that deal as a history entry instead of creating another card. With several contacts, a new one is created and the card shows "Pode ser repetido" (A14), a mark that anyone with `customer:write` can dismiss.
64. The answer is always 202 with the same body for a new person, an existing one, a repeated `submission_id` or a filled trap field; the last two store nothing new.
65. Limits, in configuration: 5 submissions per IP per hour, 3 per WhatsApp per form per day, 200 per form per day (A15). They hold under parallel requests and return 429 with `Retry-After`. The WhatsApp limit answers as in criterion 64, storing nothing.
66. The route is the only business write outside the same-origin check. It ignores session cookies, accepts at most 16 KB, and answers CORS, without credentials, only to the allowed site addresses. Another site gets 403. An unknown key and a turned-off form return the same 404.
67. Text from the form is shown as plain text everywhere. Links in it are not clickable.
68. The form's screen offers ready HTML to paste into the site, including WordPress, with labels, the consent checkbox unticked and the trap field (A21). A test sends that exact HTML from another origin in a real browser. When the consent text changes, the screen says that the new HTML must be pasted, while the old one keeps working.

### Privacy

69. Each contact stores where it came from and its legal basis: Consentimento, for a form whose text is known; Procedimentos para contrato, by default for a person registered by the user, and for a form with an unknown text **[confirmar]**; or Interesse legítimo (A16).
70. Owner and admin export all the data of one contact as JSON, with a list of its files, each opened as in criterion 57. The export writes an audit record.
71. Owner and admin anonymize a contact after typing the name to confirm. Name becomes "Pessoa removida"; every other personal field, its lead data, its files and the text of its activities and follow-ups are erased. Deals keep value, dates and stage, but their description, checklist and comments are erased when no other contact is in the deal. It cannot be undone.
72. A contact in a closed deal cannot be anonymized before 5 years from the close date: 409 returns the close date and the date from which it is allowed (A17). **[confirmar]** the period against Lei 9.613/98 and the COFECI rules before the deploy.

### Isolation, permissions and quality

73. Postgres tests prove, for every entity of the module, that workspace A cannot list, read, change, move, merge or remove data of workspace B: 404 by id, absent from lists, searches, matches and counts. An id of B sent inside a body (contact, stage, label, member, deal) is refused too.
74. A test covers each role against each permission below (A18).

| Permission | owner | admin | broker | assistant | finance |
|---|---|---|---|---|---|
| `customer:read`, `customer:write` (contacts, deals, moves, activities, follow-ups, labels) | yes | yes | yes | yes | no |
| `customer:document` (reveal, write or search CPF, CNPJ and RG; files) | yes | yes | yes | no | no |
| `deal:close` (see and edit the fee, close, reopen) | yes | yes | yes | no | no |
| `customer:manage` (merge, export, anonymize) | yes | yes | no | no | no |
| stages and site forms: existing `workspace:write` | yes | yes | no | no | no |

75. In an individual account, everyone with `customer:read` sees all the deals of the workspace; there are no private deals (A19). **In an agency, from T3 on,** a broker sees only their own customers and deals, and owner and admin see all, by the permission `customer:read_all` (`accounts-and-team.md`, criteria 21 to 28; decision of 2026-12-23). Without `deal:close`, the fee is absent from every answer, and dropping on Fechado is refused with 403 and explained on screen, without mentioning the fee.
76. Every change writes an audit record in the same transaction, using only `created`, `updated`, `deleted` and `revealed`; the preview of a file writes `previewed`. Moving a card within its column does not.
77. Every screen has loading, empty and error states, works at 360 px without horizontal page scroll (the board scrolls inside its own area) and by keyboard, and has no axe violations at 360 and 1280 px, in light and dark.
78. With 2,000 deals and 5,000 contacts invented in one workspace, the first page of the board, the list and the contact search each answer in under 300 ms at the API on the CI machine.
79. A Playwright flow, on the real API, takes a deal from Novo to Fechado with three buyers and no repeated person: once by mouse at 1280 px, once by keyboard only, and once by "Mover para" at 360 px. The same flow opens the closing with missing data and completes it.
80. `make check` passes and `security-qa` has no blocking finding.
81. Labels have a unique name in the workspace, ignoring case and accents, with 1 to 40 characters, and a color from the fixed palette of the design system; at most 50 per workspace (A24). Anyone with `customer:write` creates and edits them. Removing one takes it off contacts and deals, after a confirmation that says how many use it.

## Event contract: customers → finance

Agreed with the Phase 3 PO. The same text is in `phase-3.md`; neither side changes it alone (A20). Names are constants in `shared_kernel::outbox`. The envelope carries `id`, `workspace_id` (always from the `Actor`) and `occurred_at`.

**`deal.closed`**

```json
{
  "deal_id": "uuid",
  "closing_id": "uuid",
  "closed_on": "2026-12-22",
  "sale_value_cents": 35000000,
  "fee_cents": 910000,
  "fee_percentage": "2.6000",
  "parties": [{ "contact_id": "uuid", "role": "buyer" }]
}
```

**`deal.reopened`**

```json
{ "deal_id": "uuid", "closing_id": "uuid" }
```

- `closing_id` is new at each closing and is the idempotency key. `deal_id` alone never is: a deal can close, reopen and close again.
- `closed_on` is a business date in `America/Sao_Paulo`. `sale_value_cents` > 0; `fee_cents` ≥ 0 and is the agreed amount, which wins over the percentage; `fee_percentage` is a decimal string in percentage points, with 4 places. `role` is `buyer`, `co_buyer` or `seller`.
- No name, document, contact data or free text.
- Delivery may repeat or arrive out of order. If `deal.reopened` arrives before the `deal.closed` of the same `closing_id`, the consumer keeps the cancellation and creates nothing later.
- `fee_cents` = 0 creates no commission. What a reopening does to a commission is defined in `phase-3.md`.
- Imported deals (Phase 5) do not publish `deal.closed`.
- **Without a consumer the event waits.** The dispatcher takes only the types that have a registered consumer; the others stay pending, neither failed nor discarded. When `finance` registers its consumers it receives the earlier closings too. Tests: an event with no consumer stays pending after many rounds and is delivered once a consumer exists; and every event name of the kernel is either consumed or on an explicit waiting list, so a forgotten consumer fails the build.
- To say which deal a commission belongs to, `finance` reads a port implemented in `app`: `{ deal_id, property_title, buyer_name }`. `property_title` may be null. `buyer_name` is null when the `Actor` lacks `customer:read`.

## Out of scope

- Import of the current data, batch tools and undo (Phase 5). The fields it needs already exist: `external_reference` on contact, lead and deal (the ID of the spreadsheet: kept as a reference, never unique, shown when filled), and the contract link. No route of this phase accepts `external_reference`.
- Property, development and floor plan records (Phase 4); affiliates and the event for each stage change (Phase 4.1); marketplace leads and counting leads for the plan (Phase 9).
- The commission receivable itself and any screen of `finance` (Phase 3).
- Notices by e-mail, push or WhatsApp, including for a new lead (A12); calendar sync; sending messages from the CRM; reading conversations.
- Several boards per workspace, several checklists per card, card cover, custom fields, automations, reports.
- CAPTCHA. If the limits and the trap field are not enough, it becomes a decision for Luan (external service).
- Undoing a merge or an anonymization.

## Tasks

One git worktree and one branch per task (`phase-2/<task>`), at most one day each. "Area" means the folders of that subject inside each layer of `backend/crates/customers` (`usecases/<area>`, entities, repositories, `infra/database`, `infra/http/<area>`), plus its own migration. Everything in `phase-1-handoffs.md` still applies.

### Backend

| Task | Owns | Touches | Delivers (criteria) | Depends on |
|---|---|---|---|---|
| **K2** Kernel | `shared_kernel`, exports of `auth` | `crates/shared_kernel`, `crates/auth` (moves the CPF/CNPJ rule and the encryption to the kernel, exports the limiter and the client IP, new permissions in `role.rs`), `app/src/dispatcher.rs` | shared document rule and encryption, event names, dispatcher that only takes types with a consumer, permission matrix (3, 74) | none |
| **C0** Customers base | `customers` | all of `crates/customers`, `backend/Cargo.toml`, `backend/Dockerfile`, wiring in `app` | crate; tables of contacts, leads, deals, parties, stages and activities; entities; first stages; automatic history; member port (1–3, 19, 40) | K2 |
| **C1** Contacts | `customers`: `contact` | that area | register, update, matches, search, record, reveal, birthdays (4–10, 12–14, 53) | C0 |
| **C2** Board | `customers`: `deal`, `lead`, `stage` | those areas | creation of cards, stages, moves, order, filters, list, deal data, parties (16–18, 20–37, 48) | C0 |
| **C3** Activities | `customers`: `activity`, `follow_up` | those areas | activities, follow-ups, agenda, timeline (8, 49–52, 55) | C0 |
| **C4** Documents | `customers`: `document` | that area, cleanup job in `app` | files and cleanup (56–58) | C0 |
| **C5** Labels and checklist | `customers`: `label`, `checklist` | those areas | labels and checklist (36, 81) | C0 |
| **C6** Closing | `customers`: `closing` | that area | missing data, close, lose, reopen, events, fee, contract link (39, 41–47, 59) | C2 |
| **C7** Site forms | `customers`: `lead_form` | that area, the exception in `auth` protection, limits, Caddy if needed | forms, public endpoint, CORS, limits (60–66) | C2 |
| **C8** Privacy | `customers`: `privacy` | that area | merge, export, anonymize (11, 69–72) | C1, C3, C4, C5, C6, C7 |

### Frontend

Everything of the module lives in `frontend/features/customers/<area>`; an area does not import from another, except from `shared`.

| Task | Owns | Touches | Delivers (criteria) | Depends on |
|---|---|---|---|---|
| **W0** Shared | `components/shared`, `components/ui` | those, `features/{profile,workspace}` (only to move components out), app shell | shared pieces moved from their features (`FormSheet`, `RadioField`, `SensitiveField`, `TagField`, option select); money, date and international phone fields; navigation by permission; `HomeBlock` (77) | none |
| **W0b** Customers shared | `features/customers/shared` | that folder | on mocks: contact search, possible matches, labels, member picker, timeline, follow-up item and sheet, document upload, CPF/CNPJ, RG and address fields used by W1 and W4 (5, 8, 50, 51, 56) | W0 |
| **W1** Contacts | `contacts` | its area, `/clientes` | list, form, record, reveal, documents of the contact (1–15) | W0b, C1, C3, C4 |
| **W2** Board | `board` | its area, `/negocios` | board, moves, quick creation, filters, list (24–33) | W0b, C2, C3, C5 |
| **W3** Card | `deal` | its area, `/negocios/{id}` | open card, parties, checklist, comments, documents (18, 34–40, 49, 57) | W0b, C2, C3, C4, C5 |
| **W4** Closing | `closing` | its area; the hooks W2 and W3 leave for it | close, lose, reopen (41–48) | W2, W3, C6 |
| **W5** Agenda | `agenda` | its area, `/agenda`, `/` | agenda and Início (50–54) | W0b, C1, C2, C3 |
| **W6** Settings | `settings` | its area, `/configuracoes/funil`, `/configuracoes/formularios` | stages, labels, forms, ready HTML (20–23, 60, 68, 81) | W0b, C2, C5, C7 |
| **W7** Privacy | `privacy` | its area; the menu W1 leaves for it | merge, export, anonymize (11, 70–72) | W1, C8 |

### Checks

| Task | Who | Delivers | Depends on |
|---|---|---|---|
| **Q** | `backend-qa` or `frontend-qa`, in the task's own branch | its criteria checked, always including isolation (73), permissions (74, 75), audit (76) and logs (15) | each task |
| **S** | `security-qa`, read-only | review of every backend PR and of W6; final pass (80) | each PR; all |
| **E2** | `frontend-qa` · `frontend/e2e` | flows on the real API, speed with invented data (38, 67, 68, 77–79) | all |

### What can run at the same time

1. **K2, W0.**
2. **C0**, once K2 is merged; **W0b**, once W0 is merged.
3. **C1, C2, C3, C4, C5**, once C0 is merged.
4. **C6, C7** after C2. **W1, W2, W3, W5** as soon as what they depend on is merged.
5. **C8**, **W4**, **W6**; then **W7**, **E2** and the final **S**.

Longest chain: K2 → C0 → C2 → C6 → C8 → W7 → E2. Phase 3 waits only for K2 (event names and dispatcher), not for the closing.

The worktree rules of `phase-1.md` still hold: one Postgres per worktree, one `make dev` at a time, generated files are regenerated, a new migration file per task, and areas do not import each other. Two exceptions: C6 changes the deal of C2, and C8 reads every area. A new dependency, such as a library for dragging, needs a written reason in the PR.

## Open questions

None blocks a task. Each was answered with the PO's recommendation, as the Maestro instructed; see A1–A26 in `decisions.md`.
