# Closing, losing and reopening

Built by C6 (`usecases/closing`, `infra/http/closing`). Used by W2, W3 and W4; C8 reads the close date and 3B10 the events.

## Routes

| Route | Permission | What |
|---|---|---|
| `POST /deals/{id}/close` | `customer:write` and `deal:close` | `version`, `property_title`, `sale_value_cents`, `fee`, `closed_on` |
| `POST /deals/{id}/lose` | `customer:write` | `version`, `reason`, and `text` only for `other` |
| `POST /deals/{id}/reopen` | `customer:write` and `deal:close` | `version`, `stage_id` (open), `reason` |
| `PATCH /deals/{id}` | plus `deal:close` for `fee`, plus `customer:document` for `contract_url` | the same body of C2 with those two fields |

The three answer `{ id, version, stage_id }` and put the card at the top of the column. A lost deal goes back with `POST /deals/{id}/place`, which clears the reason and the day; the history keeps them.

`deals.lost_on` is the day of the loss in São Paulo, written with the reason. Moving the card inside the lost stage keeps it. It is empty in a deal lost before the column existed: nobody guesses it, and whoever counts losses by month says how many have no date. It has no field in the API yet.

## Missing data

- `GET /deals/{id}` has `missing: { deal, contacts }`, null when the deal is closed or lost. `deal` uses `property_title`, `value_cents`, `fee` (only with `deal:close`) and `buyer`. `contacts` has only who buys and lacks something: `contact_id`, `name` and `fields` among `document`, `rg` and `address` (everything but the complement).
- Closing with something missing answers 422 with the code `closing_incomplete` and the same object in `error.missing`, where `deal` may also have `closed_on`. Any other 422 has `field`.
- The data of a person is saved with `PATCH /contacts/{id}`, apart from the closing. If a buyer changes between the check and the closing, the answer is 409 `conflict`.

## Fee

- The body has only the one that was typed: `{ "amount_cents": 910000 }` or `{ "percentage": "2.6" }`. The answer has `typed`, `amount_cents` and `percentage` with 4 places.
- Only the typed one is stored; `Fee` calculates the other from the value, so changing the value never leaves them apart.
- Without `deal:close` the key `fee` is absent, and lowering the value below the fee is accepted: a 422 would tell that there is a fee and how much it is. Closing checks it again.
- It is never in the history. The audit only says that it changed. `deal.closed` carries it.

## Rules for other areas

- `DealData::ending` is `Closed { id, closed_on }`, `Lost(reason)` or nothing. Only the use cases of this area and `place` change it.
- A closed deal locks property, value, fee and parties in `PATCH /deals/{id}` (409 `refused`). Description, due date, people in charge, contract link, labels, checklist, follow-ups, activities and files stay open. The lock is in the use case, not in `deals::update`, so a merge (C8) can still change the parties.
- C8: the close date is `deals.closed_on`, empty again after a reopening. The text of a loss or a reopening is only in `activities.body`. `contract_url` is personal data to erase or export.
- `deal.closed` and `deal.reopened` follow the contract in `product/phase-3.md` and are consumed by `finance` (`finance-commissions.md`). `app/src/deals.rs` reads the deal title and the buyer's name for it.
