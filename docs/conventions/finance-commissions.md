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
| `confirmed` | has `book_id` and `amount_cents`, and entries with `EntryOrigin::Commission(id)`; may have a partner | `issue`, `reopened` |
| `issue` | reopened, nothing changed; `issue_reason` is `received`, `passed_on` or `transfer` | `resolved` |
| `resolved` | the entries stay as they are | |
| `reopened` | its entries, if it had any, were cancelled | |

`Commission::reopened` decides from the entries of the commission: one received gives `received`; otherwise the share of a partner already passed on gives `passed_on`; otherwise one pending and linked to a transfer gives `transfer`; otherwise all are cancelled.

## Concurrency

Every change goes through `CommissionRepository::save`: one transaction that updates the commission by version and calls `write_entries`. The reopening puts **every** entry of the commission in the batch, also the ones it does not change, because `write_entries` locks each one and checks its version. An entry paired, received or edited meanwhile gives 409 `conflict`, nothing is written, and the outbox delivers the event again.

## Who sees

`CommissionDesk::find` and the queries follow the book: without one, whoever opens a company book; with one, only who opens that book, also after it is reopened. For the others it is 404, and no count or `has_other_issue` mentions it. `has_other_issue` goes on after the issue is marked as resolved while a settled entry of that commission, received or passed on to its partner, is in the book: the money is still counted, and confirming or dividing the new one would count it twice. Without any company book, 403, except for the owner, who sees what waits.

`DealDirectory` is the port to `customers`, implemented in `app/src/deals.rs`. It gives the buyer only to who has `customer:read`. `can_open` says whether the page of the deal opens for this person: false without `customer:read`, for a deal they do not see, and for one removed or that left with its broker. If it fails, `property_title` and `buyer_name` are null, `can_open` is false and the rest answers.

## Routes

| Route | What |
|---|---|
| `GET /finance/commissions?view=` | `to_review`, `issues`, `confirmed` (with the resolved) or `closed` (discarded and reopened), newest first, and always `counts` of the first two |
| `POST /finance/commissions/{id}/confirmation` | `date` and `installments`, or `parts`; `accepts_difference` after the person agreed; `similar_income_id` after the person said that the income they saw is other money |
| `POST /finance/commissions/{id}/discard`, `/restore`, `/resolution` | |
| `PUT /finance/commissions/{id}/partner` | records or changes the partner: `version`, `name`, `creci`, `creci_state`, `percentage` or `amount`, `category`, `date` |
| `DELETE /finance/commissions/{id}/partner?version=` | erases the partner and removes the entry of the share |
| `POST /finance/commissions/{id}/partner/settlement` | "Repassado": `version`, `date` and, when there is one, `account` |
| `DELETE /finance/commissions/{id}/partner/settlement?version=` | back to "A repassar", on the planned day and without the account |

- `entries` in the answer is calculated from the entries of now: "1 de 3 recebidas" is `settled_count` of `settled_count + pending_count`.
- Repeating a confirmation answers 200 with the commission as it is now and what was saved first, even when the body is another one or the deal was reopened meanwhile. **3W9**: read `data.status` before saying "Comissão confirmada."
- **Money already in the book is asked about.** When the chosen book has an income with the amount of an installment, up to 60 days before or after it (`AWAITED_COMMISSION_DAYS`), the confirmation answers 409 `similar_income` and saves nothing. `error.similar_income` has the nearest one (`id`, `amount`, `date`, `description`, `status`) and `count`, how many there are. It is a question, not a refusal: two equal incomes may both be real. The second call sends that `id` in `similar_income_id`, with everything else as before, also `accepts_difference`. If another one is the nearest by then, it asks again. A confirmation already saved never asks.
- If it is the same money, the person removes that income and confirms. With `status` `settled`, the installment is then settled with the day the money came in. With `pending`, the money did not come in and `date` is only the planned day, so the installment stays Aguardando. The same statement sent again then shows the line as Parece repetida.
- Only the chosen book is searched, after `BookAccess::open` and after the check that it is a company book: who confirms already reads its entries. Another book is never mentioned. A cancelled or removed entry, a side of a transfer and another commission are left out (`Entry::may_be_a_commission`, and the same in the SQL of `income_like`). The amount, the day and the description are only in the fields, never in the message, the log or the audit.
- **What the question does not see:** an amount that came lower, with a tax or a fee taken out; several installments in one deposit; an income in another book, or already linked to a transfer; and an import or an entry saved between the search and the confirmation.
- **Known limit, one sale closed in two deals:** when the buyer's deal and the seller's deal are both closed with a fee, each closing creates its own commission, and nothing compares one commission with another. If both are confirmed, the same money is awaited twice: a statement line settles only one of them, and the other stays Aguardando in the totals. The way out is to close one of the deals without a fee, which creates no commission, or to discard one of the two while it is still to review. A confirmed one can no longer be discarded: its installments are cancelled in Lançamentos.
- "Os lançamentos passaram para Cancelado." is for `status` `reopened` with `amount` not null.
- The entries of one commission are in `GET /finance/books/{book}/entries?commission={id}`.
- 409 `refused`: show the message and reload. 409 `conflict`: reload. 409 `similar_income`: ask, and keep what was typed.

## The share of a partner

Specified in `docs/product/partner-share.md`. Another broker, always with a CRECI, has part of a commission.

- **One rule for the numbers:** the whole commission stays income, and the share is **one** expense entry of the same book, with `EntryOrigin::CommissionShare(commission_id)`. No total, dashboard or goal knows the partner: do not subtract the share anywhere, or it counts twice. What counts installments (`entries`, `cameDifferent`) leaves the share out.
- The columns `partner_*` of `finance.commissions` say who it is and how it was typed. The situation, the date, the category and the account are only in the entry. `partner_planned_on` keeps the planned day only while the share is passed on, for undoing to give it back. The cents are in both, and only `ChangePartnerUseCase` writes them, in one transaction. One share for each commission: `entries_commission_share_key`.
- `percentage` is of `amount_cents`, with up to 4 decimal places, half a cent up, in the API and in the screen. The amount confirmed never changes, so the share does not either: an installment that came lower, or was cancelled, does not touch it.
- The entry is linked (`finance-base.md`): Lançamentos changes only the category, the subcategory and the note, and the import never settles it.
- **Version and lost answers:** the version is the one of the commission. What is already as asked answers 200, whatever the version, and saves nothing. Otherwise an old version is 409 `conflict`. Every change raises the version of the commission, also passing on.
- 409 `refused`: no book yet, no partner, a deal whose reopening closed the commission (only `DELETE …/partner` is left), a share already passed on (undo first), or an entry paired with one of another book.
- **Audit:** the commission says only that the partner, the number or the state changed, and the share and the percentage in figures. The entry has its own record, and its description has the property, never the partner.
- **Known limits:** one partner, and one payment, even when the commission comes in installments; a share typed or imported as a plain expense before is not found, and counts twice until it is cancelled; a category changed in Lançamentos while the form is open goes back to the one of the form.

The system has no `Actor`, so a reopening is not audited here: `reopened_at` dates it, and who reopened is in the audit of the deal.

## The fees of the rentals

Specified in `docs/product/rentals-monthly.md`, 27.1 to 27.14: area `rental_fee`, table `finance.rental_fees`. What a rental earned for the broker waits for a person, who sends it to a company book. `finance::rental_fees_router` exists only with `RENTAL_FEES_ENABLED`, and answers 404 in an agency.

- **The rent of others never enters.** `EarnedFee`, what the port `RentalFeeDirectory` answers, has no field for the rent, a charge, the late charges or a transfer, nor for a customer or an address. Do not add one.
- **Only ids travel and stay.** `rental.fee_recorded` and `rental.fee_changed` carry `record_id`, `rental_id` and `property_id`. What a record is worth is asked of `properties::rental_fees` each time; `amount_cents` in the table is only what the person confirmed.
- One review for each record: `(workspace_id, record_id)`. `recorded` starts it, and goes out only with the switch on. `changed` only looks again at one that exists, and goes out always.
- **Both sides meet in the version.** `ReconcileRentalFeeUseCase` always raises it. A use case reads the review first and its worth after, so a change that arrives in between ends in 409 `conflict`.
- States: `cancelled` (worth nothing before an answer, in no view), `to_review`, `discarded`, `confirmed` and `issue` (confirmed, and worth another amount now). An event never touches an entry: in an `issue` the person corrects the book and says so.
- **A receipt removed and recorded again is another record.** While a fee of a rental is confirmed with an amount that is not the one of now, no other fee of that rental is confirmed: 409 `refused`. One that went to a removed book does not count. Resolving it lifts the refusal and leaves its entry in the book, so `income_like` also returns the entries of the fees of that rental with `amount_cents` 0, and the confirmation asks. With the same month and kind (`left_in_the_book`), it asks whatever the amount, the day and the book, or refuses without saying why when the person does not open that book. The questions come one at a time and `similar_income_id` is the last one answered.
- The entry has `EntryOrigin::RentalFee(id)`, is settled, and is a plain one from then on: it is changed and removed in Lançamentos. The rental is not told.
- **Known limits:** after the entry is removed in Lançamentos, the fee stays confirmed, without `entry_on`, until the person restores it (`to_review`, refused while the entry is in the book); and the refusal above may be about a fee in a book that this person cannot open.
