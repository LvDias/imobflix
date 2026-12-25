# Finance commissions

Area `commission` of `crates/finance` (3B10). Read `finance-base.md` first. For 3W9, 3W10 and whoever changes the closing of a deal.

## Events

`infra/events.rs` has `DealConsumer`, registered in `app/src/dispatcher.rs` for `deal.closed` and `deal.reopened`. Delivery repeats and has no order, so the key is always `(workspace_id, closing_id)`, unique in `finance.commissions`:

- `deal.closed` inserts, or does nothing when the closing is known. A fee of zero creates nothing.
- `deal.reopened` that arrives first inserts a row without the data of the deal (`closed_on` null). It takes the place of the closing, so the late `deal.closed` creates nothing. No query returns that row.
- An invalid payload fails with a text that has no amount, since `last_error` is stored.

There is no event for a corrected fee: a closed deal is locked, so the correction is a reopening and a new closing, with another `closing_id`.

## States

| `status` | What | Next |
|---|---|---|
| `to_review` | waits; no book | `confirmed`, `discarded`, `reopened` |
| `discarded` | | `to_review`, `reopened` |
| `confirmed` | has `book_id` and `amount_cents`, and entries with `EntryOrigin::Commission(id)` | `issue`, `reopened` |
| `issue` | reopened, nothing changed; `issue_reason` is `received` or `transfer` | `resolved` |
| `resolved` | the entries stay as they are | |
| `reopened` | its entries, if it had any, were cancelled | |

`Commission::reopened` decides from the entries of the commission: one received gives `received`; otherwise one pending and linked to a transfer gives `transfer`; otherwise all are cancelled.

## Concurrency

Every change goes through `CommissionRepository::save`: one transaction that updates the commission by version and calls `write_entries`. The reopening puts **every** entry of the commission in the batch, also the ones it does not change, because `write_entries` locks each one and checks its version. An entry paired, received or edited meanwhile gives 409 `conflict`, nothing is written, and the outbox delivers the event again.

## Who sees

`CommissionDesk::find` and the queries follow the book: without one, whoever opens a company book; with one, only who opens that book, also after it is reopened. For the others it is 404, and no count or `has_other_issue` mentions it. Without any company book, 403, except for the owner, who sees what waits.

`DealDirectory` is the port to `customers`, implemented in `app/src/deals.rs`. It gives the buyer only to who has `customer:read`. `can_open` says whether the page of the deal opens for this person: false without `customer:read`, for a deal they do not see, and for one removed or that left with its broker. If it fails, `property_title` and `buyer_name` are null, `can_open` is false and the rest answers.

## Routes

| Route | What |
|---|---|
| `GET /finance/commissions?view=` | `to_review`, `issues`, `confirmed` (with the resolved) or `closed` (discarded and reopened), newest first, and always `counts` of the first two |
| `POST /finance/commissions/{id}/confirmation` | `date` and `installments`, or `parts`; `accepts_difference` after the person agreed |
| `POST /finance/commissions/{id}/discard`, `/restore`, `/resolution` | |

- `entries` in the answer is calculated from the entries of now: "1 de 3 recebidas" is `settled_count` of `settled_count + pending_count`.
- Repeating a confirmation answers 200 with the commission as it is now and what was saved first, even when the body is another one or the deal was reopened meanwhile. **3W9**: read `data.status` before saying "Comissão confirmada."
- "Os lançamentos passaram para Cancelado." is for `status` `reopened` with `amount` not null.
- The entries of one commission are in `GET /finance/books/{book}/entries?commission={id}`.
- 409 `refused`: show the message and reload. 409 `conflict`: reload.

The system has no `Actor`, so a reopening is not audited here: `reopened_at` dates it, and who reopened is in the audit of the deal.
