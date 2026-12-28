# Activities, follow-ups and timeline

Built by C3 (`usecases/activity`, `usecases/follow_up`). Types: `frontend/lib/api/schema.d.ts`. Used by W1, W3 and W5; C7 writes the site form entries and C8 reads both tables.

## Routes

| Route | What |
|---|---|
| `GET /contacts/{id}/timeline`, `GET /deals/{id}/timeline` | `type=record` ("Comentários e contatos"), `type=history` ("Mudanças"), or neither ("Tudo"); `type=proposal`, below; `page`, `per_page` (20) |
| `POST /activities` | exactly one of `contact_id` and `deal_id`; `kind`, `occurred_at`, `text`, `amount_cents`. A comment on the card is a `note` on the deal. Takes an `action_id`, below |
| `PUT`, `DELETE /activities/{id}` | the whole record, `PUT` with the `version` that was read (409 `conflict` when it changed or was erased): an omitted text or amount is erased. The author and the contact or deal stay |
| `POST /activities/{id}/answer` | the answer of a proposal, below |
| `GET /proposals/open` | the open proposals of the deals in progress, for Início, below; `page`, `per_page` |
| `GET /follow-ups` | open ones only. `when`, `assignee`, `contact_id`, `deal_id`, `page`, `per_page` (up to 100). `contact.whatsapp`, below |
| `POST /follow-ups`, `PUT`, `DELETE /follow-ups/{id}` | the whole follow-up: an omitted `due_time` or `deal_id` is erased. `POST` takes an `action_id`, below. `PUT` takes `seen`, below |
| `POST /follow-ups/{id}/complete` | `{}`, or `kind` and `text`; a text without `kind` is a note |

## The number of the customer

`contact.whatsapp` of a follow-up is decided in the query. It comes when the customer is neither removed nor gone with a broker, **and** the person sees their record or the customer still takes part in the deal of that same follow-up. Otherwise it is null, and the answer never says why. So who only has the deal loses it when the customer is taken out, and the owner of the account keeps it. The follow-up of a deal outlives a customer who was taken out and then removed: nobody gets that number. It is in no event, log or audit, and the assistant, which reads the same route, does not pass it on (`assistant_tools`, with a test).

## Sending again after a lost answer

- `action_id` of `POST /follow-ups` and `POST /activities` is made by the client once per form and content (`useActionId`) and repeated until an answer arrives. A repetition answers the first record, whatever the other fields and also when it was completed or edited meanwhile, and records nothing. Two at the same time register one.
- Only who sent it gets the first one back. The code of somebody else of the account, or of a record that was removed or is out of sight, is 404. Another account never meets it.
- It is optional: a page opened before the version that sends it goes on working, without this protection.
- The history that the system writes and the result of a completed follow-up have none: a follow-up is completed once.
- It is of one request and not of the record: the copy of a departure and the arrival leave it empty.
- Closing the form and filling another one is another record.
- Known limit, as in Finance: when the answer is lost and the person changes the content before saving again, there are two records.
- The comment on a deal keeps the code while the text is the same, whatever the time of each try, and changes it after each one saved.

## Timeline

Each entry has the shape of `TimelineEntry` in `features/customers/shared`: `id`, `type`, `author` (null is the system), `deal` (`id`, `property_title`), `occurred_at`, and then:

- `type: "record"`: `version`, `kind`, `text`, `amount_cents`, `can_edit`;
- `type: "history"`: `change`, with its `kind` and the names already written in;
- `type: "site_form"` (C7): `form_name`, as it was on the day, and `text`, the message of the visitor or null. `author` is always null and `deal` is always there. One for every submission, also when it made the card. The filter `type=history` brings it; `type=record` does not.

Newest first; ties by `id`. The timeline of a contact has what is about it and everything of the deals it takes part in now, including the changes of the other people there. A change that added or removed it stays, also after it left the deal.

## Agenda

- `when`: `late`, `today`, `next`, and `until_today`, which is late and today together, late first (the block "Para hoje" reads it whole and shows the ones of today first). Order: date, then time, those without a time last. The number of a group is `meta.total`.
- Late: from the next day on, with or without a time. `today` is the whole day, also what its time has passed: the client marks it with `hasPassedToday`. Same rule in the board (C2) and in `isLate` of the client, always in `America/Sao_Paulo`.
- `from` and `to`, both or none and at most 42 days (`infra/http/period.rs`, also in `/contacts/birthdays`): the days of the calendar. Only with them do the completed ones come, with `is_completed`.
- `assignee`: `me`, a **member** id, or `nobody`. Without it, everyone's.
- `nobody` is what was left by who is no longer in the workspace. It needs `customer:manage` (403); hand one over with `PUT` and a new `assignee_id`. In the other lists these come with `assignee: null`.

## Errors

| Answer | When |
|---|---|
| 422 on `action`, `due_on`, `due_time`, `assignee_id`, `contact_id`, `deal_id` | follow-up. `action` is one line, 1 to **200** characters |
| 422 on `property_id`, `note`, `due_time`, `action` | visit, below |
| 422 on `kind`, `text`, `visit_outcome` | completing |
| 422 on `contact_id`, `deal_id`, `kind`, `occurred_at`, `text`, `amount_cents`, `proposal`, `valid_until` | activity. `text` up to 2,000 |
| 403 | changing a record of someone else without `customer:manage` |
| 404 | the record, contact or deal of the address is not in this workspace or was removed; an automatic entry cannot be changed |
| 409 | the follow-up was already completed; the activity changed, or its text was erased by an anonymization, since it was read |

`seen` in `PUT /follow-ups/{id}` has the same six fields, as the answer had them when the person started to edit: `assignee_id`, `contact_id` and `deal_id` are the `id` of `assignee`, `contact` and `deal`, null when those are. When the follow-up is no longer so, 409 `refused` with the message to show, and nothing is saved; the same save sent again answers 200. It is optional: without it, the last save wins.

## Visits

A visit (`../product/visits.md`) is a follow-up with `visit` (`property_id`, `note`), behind `VISITS_ENABLED`. Everything above holds for it.

- The place is in `action`, as `Visita: {lugar}`, so that whoever reads only the text says it too. `due_time` is required.
- `visit` in `POST` makes one, and nothing changes the kind later. `PUT` without `visit` keeps the property and the note, for a page from before, but another `action` takes the property off; a `seen` without `visit` does not compare them.
- `property_id` is checked only when it changes: it has to be a property the person sees, neither removed, erased nor leaving. Any other answers the same 422.
- `property_code` comes null when the property was removed or the person does not see it. The text stays.
- `complete` takes `visit_outcome` (`happened`, `missed`, `cancelled`), a `text` up to 500, and `seen`, with the 409 `refused` of `PUT`. `happened` before the day of the visit is 422. The place, the day and the hour go into the text of the timeline; only `happened` is of the kind `visit`.
- Switched off, only `visit` in `POST` is refused, with 422. The visits already scheduled answer, change and complete as before.

`GET /properties/{id}/visits?state=scheduled|happened` (operation `listPropertyVisits`, behind `PROPERTY_VISITS_ENABLED`) gives the visits to a property, with `meta` and `customers`, how many different ones. Every row, `total` and `customers` go through the same scope as `/follow-ups`; nothing says that there are others. 404 for a property that the person does not see or that was removed, and while it is off.

- `follow_ups.result_id` is the activity that the completion made, of any visit or follow-up, also with the switch off. "Happened" is not a column: it is that activity being there and of the kind `visit`, so that who corrects the timeline corrects the count. It has no foreign key, because `restore-keep.sql` copies the two tables in no order.

## Proposals

A proposal with a state (`../product/proposals.md`) is the record of the kind `proposal`, of a deal, with `proposal` (`made_by`, `valid_until`, `status`, `answers_id`), behind `PROPOSALS_ENABLED`. It is in `activities.details`, and the entries without it are the ones from before, or from "Registrar contato": they have no state and nothing gives them one.

- `POST /activities` with `proposal` makes one, open, and `amount_cents` is then required. With `proposal.answers` (`id` and `version` of an open one of the other side, in the same deal) it is a counter-offer: `ActivityRepository::answer` saves it and marks the other as `countered`, or nothing.
- `PUT` changes `valid_until` only when it comes with `proposal`, for a page from before. `made_by` and the kind never change.
- `POST /activities/{id}/answer` takes `action_id`, `version` and `status` (`accepted`, `refused`, `withdrawn`, or `open`, which undoes). Any person with `customer:write` who sees the deal. It writes a `proposal_answered` in the history, which carries the `action_id`.
- `status` is `expired` only in what is read: `Proposal::is_expired`, in São Paulo. In the database it stays `open`.
- 409 `conflict` when it changed since it was read. 409 `refused`, with the message to show, when it already has an answer, the deal has another accepted one, or the counter-offer of a countered one is still there; also in `PUT` and `DELETE` of one that has an answer.
- One accepted in each deal is `activities_accepted_proposal_unique`. `targets::hold` does not serialize two answers: the version and this index do.
- What holds a deal in a departure looks at the kind, so both hold it and the state changes nothing (`customers-ownership.md`).
- Switched off, `proposal`, `type=proposal` and the answer are refused with 422, and no answer has `proposal`. The 409 of one with an answer still holds.
- `GET /proposals/open` (`ActivityRepository::open_proposals`) is of who sees the deal (`sees_deal`), by deadline: still in time, expired, without one. `activities_open_proposals_idx` finds them. A deal whose people were all erased is out. It is always mounted, and answers 404 unless `PROPOSALS_ENABLED` and `PROPOSALS_ON_HOME_ENABLED` are both on. The chat does not have it.

An id inside a body that is not in this workspace is always 422 on its field, never 404, so that 404 and 409 `conflict` mean "Este follow-up já foi concluído ou removido". The contact must take part in the deal, checked when either of them changes. `due_time` is `HH:MM`.

## Rules for other areas

- Both leave the screens with what they are about: with the deal when they have one, otherwise with the contact. The rows stay, and `targets::LIVE` is the condition.
- `targets::hold` locks the contact and then the deal, and gives the 422 above.
- The audit keeps ids, kind, dates and amount, and only says that `text` or `action` changed. C8 erases `activities.body`, `follow_ups.action` and `follow_ups.note`.
- A completed follow-up with no result leaves no entry in the timeline, but counts as movement of the deal (`completed_at`).

## Known limits

- The block of proposals reads the accepted one and then the newest of the deal, up to 100 (the order of `type=proposal`), and says so when there are more.
- When the timeline itself answers 404 (contact removed meanwhile), "Recarregar" in the sheet says "Não foi possível recarregar. Tente de novo." instead of that the contact was removed. Nothing is written.
- In a deal with "Mostrar" on, a record that leaves the filter would be called no longer editable by "Recarregar".
